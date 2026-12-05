# Flounder mobile

O Flounder de celular: **o mesmo motor nativo do desktop** (Rust + egui/eframe + wgpu), em
janela de celular. As telas usam os dados da API do backend e os cálculos de `flounder::model`.
Ao abrir no Android pela primeira vez, informe o código de acesso em **Conectar ao servidor**.
O app guarda a sessão no armazenamento privado do Android e sincroniza os dados ao abrir.

## Rodar (janela de celular no desktop)

```sh
cargo run --manifest-path mobile/Cargo.toml
```

Capturas com dados de teste (requer Vulkan ou renderização via software):

```sh
cargo test --manifest-path mobile/Cargo.toml --test snap -- --ignored
# → mobile/docs/screenshots/{inicio,fluxo,cartoes,casa,consultor,pareamento}.png
```

## Estrutura

| Arquivo | Papel |
|---|---|
| `src/app.rs` | Casca: topo, barra do mês, barra de abas, ação de novo lançamento, despacho das telas. |
| `src/theme.rs` | Paleta do mockup e helpers (`card`, `money` com centavos menores, `chip`, barras, `avatar`). |
| `src/view_model.rs` e `src/converter.rs` | Dados exibidos nas telas e conversão do estado sincronizado. |
| `src/screens/` | As telas: `home` (Início), `flow` (Fluxo), `cards` (Cartões), `house` (Casa). |

## Caminho para o celular (Android) — APK

O mesmo binário nativo empacotado como APK pelo [xbuild](https://github.com/rust-mobile/xbuild),
sem Gradle. Requisitos (um só, na primeira vez): JDK 17, Android SDK + NDK (via `sdkmanager`)
e `rustup target add aarch64-linux-android`.

```sh
export JAVA_HOME=~/tools/jdk-17.0.21+9
export ANDROID_HOME=~/Android/Sdk
export NDK_HOME=$ANDROID_HOME/ndk/27.2.12479018
export PATH="$JAVA_HOME/bin:$PATH"
x build --release --platform android --arch arm64 --format apk
# → mobile/target/x/release/android/flounder-mobile.apk
#   (config do APK: mobile/manifest.yaml; ícone ≥512px em mobile/assets/)
```

`android_main` (NativeActivity) vive em `mobile/src/lib.rs`; o `Cargo.toml` do mobile tem os
metadados do APK (pacote `br.com.felipemayer.flounder`, minSdk 26). Instalar: copie o APK pro
celular e abra, ou `adb install`. O APK 0.2.1 também fica em
`https://finance.felipemayer.com.br/releases/Flounder-0.2.1-arm64.apk`.

iOS exige Xcode/macOS (fase futura, em uma máquina Apple — o código egui é o mesmo).

## Atualização no Android

O Flounder verifica novas versões ao abrir. Quando encontra um APK compatível, aparece um
ponto azul no menu. Em **Ajustes → Atualização do app**, baixe a versão e abra o instalador do
Android. Na primeira vez, o Android pode pedir autorização para instalar pelo Flounder.

`scripts/package-android.sh` gera os APKs ARM64 e x86_64 em `dist/`. Ao lançar uma versão,
atualize `version_name` no manifesto junto com o `Cargo.toml` da raiz e calcule `version_code`
como `major × 1.000.000 + minor × 1.000 + patch`. O script valida os dois valores.
O workflow inclui os APKs nas releases do GitHub quando o segredo `ANDROID_SIGNING_PEM`
contém a chave RSA de 2048 bits e o certificado em PEM. Use a mesma assinatura a cada release.

O servidor próprio também pode servir os APKs se forem copiados para `RELEASES_DIR` no formato
`Flounder-<versão>-arm64.apk` e `Flounder-<versão>-x86_64.apk`. O Flounder consulta esse índice
por arquitetura e usa a release do GitHub quando o servidor não oferece uma atualização.
O APK de teste do xbuild usa uma assinatura própria de desenvolvimento. Instalações com essa
assinatura precisam de uma primeira instalação do APK de produção para receber releases oficiais.

## Telas

- Início: saldo previsto com barra empilhada, repartição, salário, contas a pagar com tira de dias.
- Fluxo: resumo do mês (entradas/saídas/saldo) e lançamentos por dia, com cartão e compartilhadas.
- Cartões: total das faturas e um bloco por cartão (fatura, compras, disponível com barra).
- Casa: filtro Todas/Pendentes/Pagas, contas com checkbox (marca paga e recalcula), meio a meio.
- Novo lançamento: salva no backend e atualiza o mês aberto.
- Ajustes: exibe o membro autenticado, orçamentos, ações do assistente e atualização do app.
