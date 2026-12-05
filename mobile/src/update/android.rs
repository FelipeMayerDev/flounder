use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use jni::objects::{JObject, JObjectArray, JString, JValue};
use jni::refs::Global;
use jni::{Env, JavaVM};
use serde::{Deserialize, Serialize};
use winit::platform::android::activity::AndroidApp;

use super::{Pacote, pacote};
use flounder::update::{Release, latest, newer};

const GITHUB_INDEX: &str = "https://api.github.com/repos/FelipeMayerDev/flounder/releases/latest";
const APK_MIME: &str = "application/vnd.android.package-archive";
const ARQUIVO: &str = "Flounder-atualizacao.apk";

#[derive(Serialize, Deserialize)]
struct Download {
    id: i64,
    versao: String,
    bytes: u64,
}

#[derive(Default)]
enum Estado {
    #[default]
    Inicial,
    Buscando(Receiver<Result<Option<Pacote>, String>>),
    Atual,
    Disponivel(Pacote),
    Baixando(Download),
    Pronta(Download),
    Falhou(String),
}

#[derive(Default)]
pub(crate) struct Update {
    estado: Estado,
    versao: String,
    proxima_consulta: Option<Instant>,
    instrucoes: Option<String>,
}

impl Update {
    pub(crate) fn disponivel(&self) -> bool {
        matches!(self.estado, Estado::Disponivel(_) | Estado::Pronta(_))
    }

    pub(crate) fn poll(&mut self, app: &AndroidApp, ctx: &egui::Context) {
        match &self.estado {
            Estado::Inicial => {
                let Ok(versao) = instalada(app) else {
                    self.estado = Estado::Falhou("Não foi possível ler a versão instalada.".into());
                    return;
                };
                self.versao = versao;
                if let Some(download) = ler_download(app) {
                    if newer(&self.versao, &download.versao) {
                        self.estado = Estado::Baixando(download);
                        ctx.request_repaint();
                        return;
                    }
                    descartar(app, download.id);
                }
                self.verificar(ctx);
            }
            Estado::Buscando(rx) => {
                self.estado = match rx.try_recv() {
                    Ok(Ok(Some(pacote))) => Estado::Disponivel(pacote),
                    Ok(Ok(None)) => Estado::Atual,
                    Ok(Err(erro)) => Estado::Falhou(erro),
                    Err(TryRecvError::Disconnected) => {
                        Estado::Falhou("A verificação foi interrompida.".into())
                    }
                    Err(TryRecvError::Empty) => return,
                };
            }
            Estado::Baixando(download) => {
                let agora = Instant::now();
                if let Some(proxima) = self.proxima_consulta
                    && agora < proxima
                {
                    ctx.request_repaint_after(proxima - agora);
                    return;
                }
                let id = download.id;
                self.estado = match status_download(app, id) {
                    Ok(1 | 2 | 4) => {
                        let intervalo = Duration::from_millis(500);
                        self.proxima_consulta = Some(agora + intervalo);
                        ctx.request_repaint_after(intervalo);
                        return;
                    }
                    Ok(8) => {
                        let Estado::Baixando(download) = std::mem::take(&mut self.estado) else {
                            unreachable!()
                        };
                        Estado::Pronta(download)
                    }
                    _ => {
                        descartar(app, id);
                        Estado::Falhou("Não foi possível baixar o APK. Tente de novo.".into())
                    }
                };
            }
            _ => {}
        }
    }

    pub(crate) fn show(&mut self, ui: &mut egui::Ui, app: &AndroidApp) {
        use flounder::widgets as w;
        let c = crate::theme::cores();
        ui.label(
            egui::RichText::new("Atualização do app")
                .font(w::semibold(13.0))
                .color(c.ink),
        );
        if !self.versao.is_empty() {
            w::caption(ui, format!("Versão instalada: {}", self.versao));
        }
        match &self.estado {
            Estado::Inicial | Estado::Buscando(_) => {
                w::caption(ui, "Verificando atualizações…");
            }
            Estado::Atual => {
                w::caption(ui, "Nenhum APK mais novo disponível para este dispositivo.");
                if ui.button("Verificar agora").clicked() {
                    self.verificar(ui.ctx());
                }
            }
            Estado::Disponivel(pacote) => {
                w::caption(ui, format!("Versão {} disponível", pacote.versao));
                if w::primary_button(ui, "Baixar atualização").clicked() {
                    self.estado =
                        iniciar_download(app, pacote).map_or_else(Estado::Falhou, Estado::Baixando);
                    ui.ctx().request_repaint();
                }
            }
            Estado::Baixando(download) => {
                w::caption(ui, format!("Baixando versão {}…", download.versao));
                if ui.button("Cancelar download").clicked() {
                    descartar(app, download.id);
                    self.verificar(ui.ctx());
                }
            }
            Estado::Pronta(download) => {
                w::caption(
                    ui,
                    format!("Versão {} pronta para instalar", download.versao),
                );
                if let Some(aviso) = &self.instrucoes {
                    w::caption(ui, aviso);
                }
                if w::primary_button(ui, "Instalar atualização").clicked() {
                    match instalar(app, download) {
                        Ok(true) => self.instrucoes = None,
                        Ok(false) => {
                            self.instrucoes = Some("Permita a instalação para o Flounder no Android. Ao voltar, toque em Instalar atualização.".into());
                        }
                        Err(erro) => {
                            descartar(app, download.id);
                            self.estado = Estado::Falhou(erro);
                        }
                    }
                }
            }
            Estado::Falhou(erro) => {
                w::caption(ui, erro);
                if ui.button("Tentar de novo").clicked() {
                    self.estado = Estado::Inicial;
                    ui.ctx().request_repaint();
                }
            }
        }
    }

    fn verificar(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let (ctx, instalada) = (ctx.clone(), self.versao.clone());
        self.instrucoes = None;
        self.estado = Estado::Buscando(rx);
        std::thread::spawn(move || {
            let resposta = verificar_releases(&instalada);
            let _ = tx.send(resposta);
            ctx.request_repaint();
        });
    }
}

fn verificar_releases(instalada: &str) -> Result<Option<Pacote>, String> {
    let abi = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    let servidor = flounder::backend::SERVIDOR;
    let indice = format!("{servidor}/releases/latest?platform=android-{abi}");
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(8)))
        .build()
        .into();
    let consultar = |url: &str| -> Result<Option<Release>, String> {
        match agent
            .get(url)
            .header("User-Agent", "flounder-android")
            .call()
        {
            Ok(mut resposta) => {
                let body = resposta
                    .body_mut()
                    .with_config()
                    .limit(512 * 1024)
                    .read_to_string()
                    .map_err(|_| "Não foi possível ler o índice de atualizações.".to_owned())?;
                latest(&body).map(Some)
            }
            Err(ureq::Error::StatusCode(404)) => Ok(None),
            Err(_) => Err(
                "Não foi possível verificar atualizações. Confira a conexão e tente de novo."
                    .into(),
            ),
        }
    };
    let proprio = consultar(&indice);
    let pacote_proprio = proprio
        .as_ref()
        .ok()
        .and_then(Option::as_ref)
        .and_then(|release| pacote(release, instalada, abi, Some(servidor)));
    if pacote_proprio.is_some() {
        return Ok(pacote_proprio);
    }
    match consultar(GITHUB_INDEX) {
        Ok(release) => Ok(release
            .as_ref()
            .and_then(|release| pacote(release, instalada, abi, None))),
        Err(_) if proprio.is_ok() => Ok(None),
        Err(erro) => Err(erro),
    }
}

fn arquivo_estado(app: &AndroidApp) -> Option<PathBuf> {
    Some(app.internal_data_path()?.join("atualizacao.json"))
}

fn ler_download(app: &AndroidApp) -> Option<Download> {
    serde_json::from_slice(&fs::read(arquivo_estado(app)?).ok()?).ok()
}

fn salvar_download(path: &Path, download: &Download) -> std::io::Result<()> {
    let temp = path.with_extension("part");
    fs::write(&temp, serde_json::to_vec(download)?)?;
    fs::rename(temp, path)
}

fn android<T>(
    app: &AndroidApp,
    f: impl FnOnce(&mut Env<'_>, &JObject<'_>) -> jni::errors::Result<T>,
) -> Result<T, String> {
    // A JVM e a referência global da Activity pertencem ao AndroidApp.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| {
        env.with_local_frame(32, |env| {
            let ptr = app.activity_as_ptr().cast();
            let activity = unsafe { env.as_cast_raw::<Global<JObject>>(&ptr)? };
            let resultado = f(env, activity.as_ref());
            if resultado.is_err() && env.exception_check() {
                env.exception_clear();
            }
            resultado
        })
    })
    .map_err(|erro: jni::errors::Error| format!("Android: {erro}"))
}

fn manager<'a>(env: &mut Env<'a>, atividade: &JObject<'_>) -> jni::errors::Result<JObject<'a>> {
    let servico = env.new_string("download")?;
    env.call_method(
        atividade,
        jni::jni_str!("getSystemService"),
        jni::jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
        &[JValue::Object(&servico)],
    )?
    .l()
}

fn uri<'a>(env: &mut Env<'a>, texto: &str) -> jni::errors::Result<JObject<'a>> {
    let texto = env.new_string(texto)?;
    env.call_static_method(
        jni::jni_str!("android/net/Uri"),
        jni::jni_str!("parse"),
        jni::jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;"),
        &[JValue::Object(&texto)],
    )?
    .l()
}

fn pasta_download(app: &AndroidApp) -> Option<PathBuf> {
    Some(app.external_data_path()?.join("Download"))
}

fn iniciar_download(app: &AndroidApp, pacote: &Pacote) -> Result<Download, String> {
    let estado = arquivo_estado(app).ok_or("Armazenamento interno indisponível.")?;
    let arquivo = pasta_download(app)
        .ok_or("Armazenamento de downloads indisponível.")?
        .join(ARQUIVO);
    match fs::remove_file(&arquivo) {
        Ok(()) => {}
        Err(erro) if erro.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err("Não foi possível limpar o download anterior.".into()),
    }
    let id = android(app, |env, atividade| {
        let manager = manager(env, atividade)?;
        let url = uri(env, &pacote.url)?;
        let request = env.new_object(
            jni::jni_str!("android/app/DownloadManager$Request"),
            jni::jni_sig!("(Landroid/net/Uri;)V"),
            &[JValue::Object(&url)],
        )?;
        let pasta = env.new_string("Download")?;
        let arquivo = env.new_string(ARQUIVO)?;
        env.call_method(&request, jni::jni_str!("setDestinationInExternalFilesDir"),
            jni::jni_sig!("(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)Landroid/app/DownloadManager$Request;"),
            &[JValue::Object(atividade), JValue::Object(&pasta), JValue::Object(&arquivo)])?;
        let titulo = env.new_string(format!("Flounder {}", pacote.versao))?;
        env.call_method(
            &request,
            jni::jni_str!("setTitle"),
            jni::jni_sig!("(Ljava/lang/CharSequence;)Landroid/app/DownloadManager$Request;"),
            &[JValue::Object(&titulo)],
        )?;
        let mime = env.new_string(APK_MIME)?;
        env.call_method(
            &request,
            jni::jni_str!("setMimeType"),
            jni::jni_sig!("(Ljava/lang/String;)Landroid/app/DownloadManager$Request;"),
            &[JValue::Object(&mime)],
        )?;
        env.call_method(
            &manager,
            jni::jni_str!("enqueue"),
            jni::jni_sig!("(Landroid/app/DownloadManager$Request;)J"),
            &[JValue::Object(&request)],
        )?
        .j()
    })?;
    let download = Download {
        id,
        versao: pacote.versao.clone(),
        bytes: pacote.bytes,
    };
    if salvar_download(&estado, &download).is_err() {
        descartar(app, id);
        return Err("Não foi possível salvar o estado do download.".into());
    }
    Ok(download)
}

fn status_download(app: &AndroidApp, id: i64) -> Result<i32, String> {
    android(app, |env, atividade| {
        let manager = manager(env, atividade)?;
        let query = env.new_object(
            jni::jni_str!("android/app/DownloadManager$Query"),
            jni::jni_sig!("()V"),
            &[],
        )?;
        let ids = env.new_long_array(1)?;
        ids.set_region(env, 0, &[id])?;
        env.call_method(
            &query,
            jni::jni_str!("setFilterById"),
            jni::jni_sig!("([J)Landroid/app/DownloadManager$Query;"),
            &[JValue::Object(&ids)],
        )?;
        let cursor = env
            .call_method(
                &manager,
                jni::jni_str!("query"),
                jni::jni_sig!("(Landroid/app/DownloadManager$Query;)Landroid/database/Cursor;"),
                &[JValue::Object(&query)],
            )?
            .l()?;
        if cursor.is_null() {
            return Ok(0);
        }
        let estado = (|| -> jni::errors::Result<i32> {
            if !env
                .call_method(
                    &cursor,
                    jni::jni_str!("moveToFirst"),
                    jni::jni_sig!("()Z"),
                    &[],
                )?
                .z()?
            {
                return Ok(0);
            }
            let coluna = env.new_string("status")?;
            let indice = env
                .call_method(
                    &cursor,
                    jni::jni_str!("getColumnIndexOrThrow"),
                    jni::jni_sig!("(Ljava/lang/String;)I"),
                    &[JValue::Object(&coluna)],
                )?
                .i()?;
            env.call_method(
                &cursor,
                jni::jni_str!("getInt"),
                jni::jni_sig!("(I)I"),
                &[JValue::Int(indice)],
            )?
            .i()
        })();
        if estado.is_err() && env.exception_check() {
            env.exception_clear();
        }
        env.call_method(&cursor, jni::jni_str!("close"), jni::jni_sig!("()V"), &[])?;
        estado
    })
}

fn descartar(app: &AndroidApp, id: i64) {
    let _ = android(app, |env, atividade| {
        let manager = manager(env, atividade)?;
        let ids = env.new_long_array(1)?;
        ids.set_region(env, 0, &[id])?;
        env.call_method(
            &manager,
            jni::jni_str!("remove"),
            jni::jni_sig!("([J)I"),
            &[JValue::Object(&ids)],
        )?;
        Ok(())
    });
    if let Some(path) = arquivo_estado(app) {
        let _ = fs::remove_file(path);
    }
}

fn package_manager<'a>(
    env: &mut Env<'a>,
    atividade: &JObject<'_>,
) -> jni::errors::Result<JObject<'a>> {
    env.call_method(
        atividade,
        jni::jni_str!("getPackageManager"),
        jni::jni_sig!("()Landroid/content/pm/PackageManager;"),
        &[],
    )?
    .l()
}

fn package_name<'a>(
    env: &mut Env<'a>,
    atividade: &JObject<'_>,
) -> jni::errors::Result<JObject<'a>> {
    env.call_method(
        atividade,
        jni::jni_str!("getPackageName"),
        jni::jni_sig!("()Ljava/lang/String;"),
        &[],
    )?
    .l()
}

fn package_info<'a>(
    env: &mut Env<'a>,
    pm: &JObject<'_>,
    nome: &JObject<'_>,
    flags: i32,
) -> jni::errors::Result<JObject<'a>> {
    env.call_method(
        pm,
        jni::jni_str!("getPackageInfo"),
        jni::jni_sig!("(Ljava/lang/String;I)Landroid/content/pm/PackageInfo;"),
        &[JValue::Object(nome), JValue::Int(flags)],
    )?
    .l()
}

fn versao_info(env: &mut Env<'_>, info: &JObject<'_>) -> jni::errors::Result<String> {
    let nome = env
        .get_field(
            info,
            jni::jni_str!("versionName"),
            jni::jni_sig!("Ljava/lang/String;"),
        )?
        .l()?;
    JString::cast_local(env, nome)?.try_to_string(env)
}

fn instalada(app: &AndroidApp) -> Result<String, String> {
    android(app, |env, atividade| {
        let pm = package_manager(env, atividade)?;
        let nome = package_name(env, atividade)?;
        let info = package_info(env, &pm, &nome, 0)?;
        versao_info(env, &info)
    })
}

fn certificados(env: &mut Env<'_>, info: &JObject<'_>) -> jni::errors::Result<Vec<String>> {
    let assinaturas = env
        .get_field(
            info,
            jni::jni_str!("signatures"),
            jni::jni_sig!("[Landroid/content/pm/Signature;"),
        )?
        .l()?;
    if assinaturas.is_null() {
        return Ok(Vec::new());
    }
    let assinaturas = JObjectArray::<JObject>::cast_local(env, assinaturas)?;
    let mut valores = Vec::new();
    for i in 0..assinaturas.len(env)? {
        let assinatura = assinaturas.get_element(env, i)?;
        let texto = env
            .call_method(
                &assinatura,
                jni::jni_str!("toCharsString"),
                jni::jni_sig!("()Ljava/lang/String;"),
                &[],
            )?
            .l()?;
        valores.push(JString::cast_local(env, texto)?.try_to_string(env)?);
    }
    valores.sort_unstable();
    Ok(valores)
}

/// true abre o instalador, false abre a preferência de instalação do próprio app.
fn instalar(app: &AndroidApp, download: &Download) -> Result<bool, String> {
    let arquivo = pasta_download(app)
        .ok_or("Armazenamento de downloads indisponível.")?
        .join(ARQUIVO);
    if !fs::metadata(&arquivo).is_ok_and(|m| m.len() == download.bytes) {
        return Err("O APK baixado está incompleto. Baixe novamente.".into());
    }
    let resultado = android(app, |env, atividade| {
        // GET_SIGNATURES também existe nas APIs 26 e 27. O instalador verifica a assinatura novamente.
        const ASSINATURAS: i32 = 0x40;
        let pm = package_manager(env, atividade)?;
        let nome = package_name(env, atividade)?;
        let instalada = package_info(env, &pm, &nome, ASSINATURAS)?;
        let caminho = env.new_string(arquivo.to_string_lossy())?;
        let nova = env
            .call_method(
                &pm,
                jni::jni_str!("getPackageArchiveInfo"),
                jni::jni_sig!("(Ljava/lang/String;I)Landroid/content/pm/PackageInfo;"),
                &[JValue::Object(&caminho), JValue::Int(ASSINATURAS)],
            )?
            .l()?;
        if nova.is_null() {
            return Ok(None);
        }
        let pacote = env
            .get_field(
                &nova,
                jni::jni_str!("packageName"),
                jni::jni_sig!("Ljava/lang/String;"),
            )?
            .l()?;
        let mesmo_pacote = env
            .call_method(
                &nome,
                jni::jni_str!("equals"),
                jni::jni_sig!("(Ljava/lang/Object;)Z"),
                &[JValue::Object(&pacote)],
            )?
            .z()?;
        let codigo = |env: &mut Env<'_>, pacote: &JObject<'_>| {
            env.get_field(pacote, jni::jni_str!("versionCode"), jni::jni_sig!("I"))?
                .i()
        };
        let assinaturas = certificados(env, &instalada)?;
        if !mesmo_pacote
            || versao_info(env, &nova)? != download.versao
            || codigo(env, &nova)? <= codigo(env, &instalada)?
            || assinaturas.is_empty()
            || certificados(env, &nova)? != assinaturas
        {
            return Ok(None);
        }
        let permitido = env
            .call_method(
                &pm,
                jni::jni_str!("canRequestPackageInstalls"),
                jni::jni_sig!("()Z"),
                &[],
            )?
            .z()?;
        let acao = env.new_string(if permitido {
            "android.intent.action.VIEW"
        } else {
            "android.settings.MANAGE_UNKNOWN_APP_SOURCES"
        })?;
        let intent = env.new_object(
            jni::jni_str!("android/content/Intent"),
            jni::jni_sig!("(Ljava/lang/String;)V"),
            &[JValue::Object(&acao)],
        )?;
        if permitido {
            let manager = manager(env, atividade)?;
            let uri = env
                .call_method(
                    &manager,
                    jni::jni_str!("getUriForDownloadedFile"),
                    jni::jni_sig!("(J)Landroid/net/Uri;"),
                    &[JValue::Long(download.id)],
                )?
                .l()?;
            if uri.is_null() {
                return Ok(None);
            }
            let mime = env.new_string(APK_MIME)?;
            env.call_method(
                &intent,
                jni::jni_str!("setDataAndType"),
                jni::jni_sig!("(Landroid/net/Uri;Ljava/lang/String;)Landroid/content/Intent;"),
                &[JValue::Object(&uri), JValue::Object(&mime)],
            )?;
            env.call_method(
                &intent,
                jni::jni_str!("addFlags"),
                jni::jni_sig!("(I)Landroid/content/Intent;"),
                &[JValue::Int(1)],
            )?;
        } else {
            let nome = JString::cast_local(env, nome)?.try_to_string(env)?;
            let origem = uri(env, &format!("package:{nome}"))?;
            env.call_method(
                &intent,
                jni::jni_str!("setData"),
                jni::jni_sig!("(Landroid/net/Uri;)Landroid/content/Intent;"),
                &[JValue::Object(&origem)],
            )?;
        }
        env.call_method(
            atividade,
            jni::jni_str!("startActivity"),
            jni::jni_sig!("(Landroid/content/Intent;)V"),
            &[JValue::Object(&intent)],
        )?;
        Ok(Some(permitido))
    })?;
    resultado.ok_or_else(|| {
        "O APK não corresponde a uma atualização assinada do Flounder instalado.".into()
    })
}
