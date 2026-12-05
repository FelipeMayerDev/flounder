//! Seleciona o APK da arquitetura da instalação e controla a atualização no Android.

use flounder::update::{Release, newer};

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
pub(crate) use android::Update;

const REPO: &str = "https://github.com/FelipeMayerDev/flounder";

#[derive(Debug, PartialEq, Eq)]
struct Pacote {
    versao: String,
    url: String,
    bytes: u64,
}

fn pacote(release: &Release, instalada: &str, abi: &str, servidor: Option<&str>) -> Option<Pacote> {
    let versao = release.tag_name.strip_prefix('v')?;
    if versao.split('.').count() != 3
        || !versao
            .split('.')
            .all(|parte| !parte.is_empty() && parte.bytes().all(|b| b.is_ascii_digit()))
        || !newer(instalada, versao)
    {
        return None;
    }
    let nome = format!("Flounder-{versao}-{abi}.apk");
    let asset = release
        .assets
        .iter()
        .find(|asset| asset.name == nome && asset.size > 0)?;
    let url = match servidor {
        Some(origem) => format!("{origem}/releases/{nome}"),
        None => format!("{REPO}/releases/download/v{versao}/{nome}"),
    };
    Some(Pacote {
        versao: versao.to_owned(),
        url,
        bytes: asset.size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use flounder::update::latest;

    #[test]
    fn seleciona_somente_apk_mais_novo_da_abi_instalada() {
        let release = latest(r#"{
            "tag_name":"v0.2.10",
            "assets":[
                {"name":"Flounder-0.2.10-arm64.apk","size":123,"browser_download_url":"https://outro.example/apk"},
                {"name":"Flounder-0.2.10-x86_64.apk","size":456,"browser_download_url":"/releases/Flounder-0.2.10-x86_64.apk"}
            ]
        }"#).unwrap();
        assert_eq!(
            pacote(&release, "0.2.9", "x86_64", Some("https://finance.example")),
            Some(Pacote {
                versao: "0.2.10".into(),
                url: "https://finance.example/releases/Flounder-0.2.10-x86_64.apk".into(),
                bytes: 456,
            })
        );
        let arm = pacote(&release, "0.2.9", "arm64", None).unwrap();
        assert_eq!(
            arm.url,
            format!("{REPO}/releases/download/v0.2.10/Flounder-0.2.10-arm64.apk")
        );
        assert_eq!(pacote(&release, "0.2.10", "arm64", None), None);
        assert_eq!(pacote(&release, "0.3.0", "arm64", None), None);
        assert_eq!(pacote(&release, "0.2.9", "x86", None), None);
    }
}
