#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Serialize;
use tauri::Manager;
use serde_json::Value;
use std::path::Path;
use std::process::Command;

/// Ponte única entre a interface e o motor: a tela manda o nome do comando e os argumentos em JSON.
/// Roda em outra thread para a janela não travar durante varreduras e diagnósticos.
#[tauri::command]
async fn motor(comando: String, args: Value) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || vindex_core::api::executar(&comando, &args))
        .await
        .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
struct Inicial {
    /// "escolher" = abrir a tela de descompactar para escolher o destino; "aqui" = extrair ao lado do arquivo
    modo: String,
    arquivo: String,
}

/// Quando o Vlop Clean é aberto pelo menu do botão direito: `Vindex.exe --extrair "C:\\x.zip"` ou `--extrair-aqui "C:\\x.zip"`.
#[tauri::command]
fn argumento_inicial() -> Option<Inicial> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    // duplo clique (ou "Abrir com") num PDF, Word, Excel, PowerPoint ou texto: o Windows manda o caminho como primeiro argumento
    if let Some(primeiro) = a.first() {
        let p = Path::new(primeiro);
        if !primeiro.starts_with("--") && p.is_file() && extensao_do_leitor(p).is_some() {
            return Some(Inicial { modo: "abrir".into(), arquivo: primeiro.clone() });
        }
    }
    let i = a.iter().position(|x| x == "--extrair" || x == "--extrair-aqui")?;
    let arquivo = a.get(i + 1)?.clone();
    if !Path::new(&arquivo).is_file() {
        return None;
    }
    Some(Inicial { modo: if a[i] == "--extrair-aqui" { "aqui".into() } else { "escolher".into() }, arquivo })
}

/// Tipos que o leitor do Vlop Clean abre e grava. Qualquer outro (programas, scripts…) é recusado de propósito.
const DOCUMENTOS: [&str; 22] = ["pdf", "docx", "xlsx", "xlsm", "pptx", "csv", "tsv", "txt", "md", "log", "json", "xml", "ini", "rtf", "xltx", "dotx", "png", "jpg", "jpeg", "webp", "gif", "bmp"];
const LIMITE_DOCUMENTO: u64 = 120 * 1024 * 1024;

fn extensao_do_leitor(p: &Path) -> Option<String> {
    let e = p.extension()?.to_str()?.to_lowercase();
    if DOCUMENTOS.contains(&e.as_str()) { Some(e) } else { None }
}

/// Lê os bytes de um documento para o leitor (resposta binária, sem converter para texto).
#[tauri::command]
fn ler_bytes(caminho: String) -> Result<tauri::ipc::Response, String> {
    let p = Path::new(&caminho);
    if !p.is_file() {
        return Err("O arquivo não existe.".into());
    }
    if extensao_do_leitor(p).is_none() {
        return Err("Esse tipo de arquivo não abre no leitor.".into());
    }
    let tamanho = std::fs::metadata(p).map_err(|e| e.to_string())?.len();
    if tamanho > LIMITE_DOCUMENTO {
        return Err("O arquivo é grande demais para abrir aqui (mais de 120 MB).".into());
    }
    std::fs::read(p).map(tauri::ipc::Response::new).map_err(|e| format!("Não consegui ler o arquivo: {e}"))
}

fn decodificar_percentual(t: &str) -> String {
    fn digito(c: u8) -> Option<u8> {
        (c as char).to_digit(16).map(|d| d as u8)
    }
    let b = t.as_bytes();
    let mut saida: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(alto), Some(baixo)) = (digito(b[i + 1]), digito(b[i + 2])) {
                saida.push(alto * 16 + baixo);
                i += 3;
                continue;
            }
        }
        saida.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&saida).into_owned()
}

/// Grava o documento editado. Só aceita os tipos do leitor: este comando nunca cria programa ou script.
#[tauri::command]
fn gravar_bytes(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(dados) = request.body() else {
        return Err("Dados inválidos.".into());
    };
    let caminho = request
        .headers()
        .get("caminho")
        .and_then(|v| v.to_str().ok())
        .map(decodificar_percentual)
        .ok_or("Faltou o caminho do arquivo.")?;
    let p = Path::new(&caminho);
    if extensao_do_leitor(p).is_none() {
        return Err("Esse tipo de arquivo não pode ser gravado pelo leitor.".into());
    }
    if dados.len() as u64 > LIMITE_DOCUMENTO {
        return Err("O arquivo ficou grande demais para gravar.".into());
    }
    // grava num arquivo ao lado e troca: se der erro no meio, o original não é perdido
    let temporario = p.with_extension(format!("{}.vindex-tmp", p.extension().and_then(|e| e.to_str()).unwrap_or("tmp")));
    std::fs::write(&temporario, dados).map_err(|e| format!("Não consegui gravar: {e}"))?;
    std::fs::rename(&temporario, p).map_err(|e| {
        let _ = std::fs::remove_file(&temporario);
        format!("Não consegui salvar o arquivo: {e}")
    })
}

fn abrir_com_o_sistema(alvo: &str) -> Result<(), String> {
    let mut c = if cfg!(windows) { Command::new("explorer") } else if cfg!(target_os = "macos") { Command::new("open") } else { Command::new("xdg-open") };
    c.arg(alvo).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Abre uma pasta no Explorador de Arquivos (só pastas que existem).
#[tauri::command]
fn abrir_pasta(caminho: String) -> Result<(), String> {
    if !Path::new(&caminho).is_dir() {
        return Err("A pasta não existe.".into());
    }
    abrir_com_o_sistema(&caminho)
}

/// Abre um arquivo com o programa padrão. Programas e scripts não abrem por aqui (só pelo próprio sistema).
#[tauri::command]
fn abrir_arquivo(caminho: String) -> Result<(), String> {
    let p = Path::new(&caminho);
    if !p.is_file() {
        return Err("O arquivo não existe.".into());
    }
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if ["exe", "msi", "bat", "cmd", "com", "scr", "ps1", "vbs", "vbe", "js", "jse", "wsf", "hta", "lnk", "pif", "reg", "jar", "dll", "sh", "appimage", "desktop", "deb", "run"].contains(&ext.as_str()) {
        return Err("Por segurança o Vlop Clean não executa programas. Abra pelo gerenciador de arquivos do computador se for confiável.".into());
    }
    abrir_com_o_sistema(&caminho)
}

/// SHA-256 obrigatório: sem o código de conferência publicado, a atualização é recusada.
fn sha256_valido(sha256: &str) -> bool {
    sha256.len() == 64 && sha256.chars().all(|c| c.is_ascii_hexdigit())
}

/// Pasta nova e imprevisível para o instalador baixado (nada de caminho fixo no temp, que outro
/// programa poderia trocar entre a conferência e a instalação). `create_dir` falha se já existir.
fn pasta_da_atualizacao(base: &Path) -> Result<std::path::PathBuf, String> {
    static CONTADOR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    for _ in 0..16 {
        let n = CONTADOR.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let pasta = base.join(format!("vlop-clean-atualizacao-{}-{nanos}-{n}", std::process::id()));
        match std::fs::create_dir(&pasta) {
            Ok(()) => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&pasta, std::fs::Permissions::from_mode(0o700));
                }
                return Ok(pasta);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Não consegui preparar a pasta da atualização: {e}")),
        }
    }
    Err("Não consegui preparar a pasta da atualização.".into())
}

/// Atualização do próprio Vlop Clean no Windows: baixa o instalador (só da release oficial), confere o SHA-256, instala em silêncio e reabre.
#[tauri::command]
fn instalar_atualizacao(url: String, sha256: String) -> Result<(), String> {
    if !cfg!(windows) {
        // no Linux a atualização é sempre em duas etapas: baixar e depois instalar
        let _ = (url, sha256);
        return Err("Use o aviso de atualização para baixar e instalar.".into());
    }
    if !url_de_atualizacao_permitida(&url) {
        return Err("Endereço de atualização não permitido.".into());
    }
    if !sha256_valido(&sha256) {
        return Err("Sem o código de conferência (SHA-256) da versão, não atualizo.".into());
    }
    let destino = pasta_da_atualizacao(&std::env::temp_dir())?.join("VindexSetup.exe");
    let atual = std::env::current_exe().map_err(|e| e.to_string())?;
    // Tudo roda num PowerShell separado, para continuar depois que este app fechar. Os valores vão por variáveis de ambiente (sem montar texto de comando com eles).
    let roteiro = "$ErrorActionPreference='Stop'; \
        [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; \
        Invoke-WebRequest -Uri $env:V_URL -OutFile $env:V_SAIDA -UseBasicParsing; \
        if ((Get-FileHash -Algorithm SHA256 $env:V_SAIDA).Hash -ne $env:V_SHA) { Remove-Item $env:V_SAIDA -Force; exit 3 }; \
        Start-Process -FilePath $env:V_SAIDA -ArgumentList '/S' -Wait; \
        Remove-Item $env:V_SAIDA -Force -ErrorAction SilentlyContinue; \
        Start-Process -FilePath $env:V_APP";
    Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-ExecutionPolicy", "Bypass", "-Command", roteiro])
        .env("V_URL", &url)
        .env("V_SAIDA", &destino)
        .env("V_SHA", sha256.to_uppercase())
        .env("V_APP", &atual)
        .spawn()
        .map_err(|e| format!("Não consegui iniciar a atualização: {e}"))?;
    // dá um respiro para o PowerShell começar e fecha o Vlop Clean (o instalador também fecharia, mas assim não trava)
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(20));
        std::process::exit(0);
    });
    Ok(())
}

// ---- Atualização em duas etapas (igual à Mayvis AI): baixar com barra de andamento e, depois, instalar quando a pessoa escolher.
struct Baixando {
    filho: std::process::Child,
    saida: std::path::PathBuf,
    total: u64,
}
static BAIXANDO: std::sync::Mutex<Option<Baixando>> = std::sync::Mutex::new(None);
static BAIXADA: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);
static SHA_BAIXADA: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Onde o instalador é baixado. No Linux fica na pasta da própria pessoa (o /tmp é de todos).
fn arquivo_da_atualizacao() -> Result<std::path::PathBuf, String> {
    if cfg!(windows) {
        return Ok(pasta_da_atualizacao(&std::env::temp_dir())?.join("VindexSetup.exe"));
    }
    let casa = std::env::var_os("HOME").ok_or("Não achei a sua pasta pessoal.")?;
    let base = std::path::PathBuf::from(casa).join(".cache/vindex");
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    Ok(pasta_da_atualizacao(&base)?.join("Vindex.deb"))
}

#[derive(Serialize)]
struct ProgressoAtualizacao {
    /// "parada", "baixando", "pronta" ou "erro"
    estado: String,
    feitos: u64,
    total: u64,
    erro: String,
}

/// Só a release oficial do Vlop Clean:
/// https://github.com/tonysantquees95-code/<vlop-clean|Vindex->/releases/download/<tag>/<instalador esperado>.
/// Aceita o nome antigo e o novo do repositório (e do arquivo) durante a transição da renomeação.
fn url_de_atualizacao_permitida(url: &str) -> bool {
    if url.chars().any(|c| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '$' | '?' | '#' | '%' | '\\')) {
        return false;
    }
    let Some(resto) = url.strip_prefix("https://github.com/tonysantquees95-code/") else { return false };
    let partes: Vec<&str> = resto.split('/').collect();
    if partes.len() != 5 || partes[1] != "releases" || partes[2] != "download" || partes[3].is_empty() {
        return false;
    }
    let repo_ok = partes[0].eq_ignore_ascii_case("vlop-clean") || partes[0].eq_ignore_ascii_case("Vindex-");
    let arquivo_ok = if cfg!(windows) {
        ["VindexSetup.exe", "VlopCleanSetup.exe"].iter().any(|a| partes[4].eq_ignore_ascii_case(a))
    } else {
        ["Vindex.deb", "VlopClean.deb"].iter().any(|a| partes[4].eq_ignore_ascii_case(a))
    };
    repo_ok && arquivo_ok
}

/// Começa a baixar o instalador (só do GitHub) numa tarefa separada. O andamento sai de `progresso_atualizacao`.
#[tauri::command]
fn baixar_atualizacao(url: String, sha256: String, tamanho: u64) -> Result<(), String> {
    if !url_de_atualizacao_permitida(&url) {
        return Err("Endereço de atualização não permitido.".into());
    }
    if !sha256_valido(&sha256) {
        return Err("Sem o código de conferência (SHA-256) da versão, não baixo a atualização.".into());
    }
    let mut g = BAIXANDO.lock().map_err(|_| "Estado da atualização indisponível.".to_string())?;
    if g.is_some() {
        return Err("Já estou baixando a atualização.".into());
    }
    let saida = arquivo_da_atualizacao()?;
    let _ = std::fs::remove_file(&saida);
    let mut comando = if cfg!(windows) {
        let roteiro = "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; \
            [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; \
            Invoke-WebRequest -Uri $env:V_URL -OutFile $env:V_SAIDA -UseBasicParsing; \
            if ((Get-FileHash -Algorithm SHA256 $env:V_SAIDA).Hash -ne $env:V_SHA) { Remove-Item $env:V_SAIDA -Force; exit 3 }";
        let mut c = Command::new("powershell");
        c.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-ExecutionPolicy", "Bypass", "-Command", roteiro])
            .env("V_URL", &url)
            .env("V_SAIDA", &saida)
            .env("V_SHA", sha256.to_uppercase());
        c
    } else {
        // texto fixo; endereço, destino e assinatura entram como argumentos, nunca dentro do comando
        let mut c = Command::new("sh");
        c.args(["-c", r#"curl -fsSL --proto '=https' -o "$2" -- "$1" || exit 1; echo "$3  $2" | sha256sum -c --status || { rm -f -- "$2"; exit 3; }"#, "vindex"])
            .arg(&url)
            .arg(&saida)
            .arg(sha256.to_lowercase());
        c
    };
    let filho = comando.spawn().map_err(|e| format!("Não consegui começar o download: {e}"))?;
    if let Ok(mut s) = SHA_BAIXADA.lock() {
        *s = sha256.to_lowercase();
    }
    *g = Some(Baixando { filho, saida, total: tamanho });
    if let Ok(mut b) = BAIXADA.lock() {
        *b = None;
    }
    Ok(())
}

#[tauri::command]
fn progresso_atualizacao() -> ProgressoAtualizacao {
    let parado = |estado: &str, erro: &str| ProgressoAtualizacao { estado: estado.into(), feitos: 0, total: 0, erro: erro.into() };
    let Ok(mut g) = BAIXANDO.lock() else { return parado("erro", "Estado da atualização indisponível.") };
    let Some(b) = g.as_mut() else {
        return if BAIXADA.lock().map(|x| x.is_some()).unwrap_or(false) { parado("pronta", "") } else { parado("parada", "") };
    };
    let feitos = std::fs::metadata(&b.saida).map(|m| m.len()).unwrap_or(0);
    match b.filho.try_wait() {
        Ok(None) => ProgressoAtualizacao { estado: "baixando".into(), feitos, total: b.total, erro: String::new() },
        Ok(Some(st)) if st.success() && b.saida.is_file() => {
            let total = feitos;
            if let Ok(mut baixada) = BAIXADA.lock() {
                *baixada = Some(b.saida.clone());
            }
            *g = None;
            ProgressoAtualizacao { estado: "pronta".into(), feitos: total, total, erro: String::new() }
        }
        Ok(Some(st)) => {
            let erro = if st.code() == Some(3) { "O arquivo baixado não confere com o publicado. Nada foi instalado." } else { "Não consegui baixar a atualização. Confira a internet e tente de novo." };
            *g = None;
            parado("erro", erro)
        }
        Err(_) => {
            *g = None;
            parado("erro", "Não consegui acompanhar o download.")
        }
    }
}

/// Linux: o sistema pede a senha, instala o pacote conferido e o Vlop Clean abre de novo.
fn instalar_no_linux(arquivo: &Path) -> Result<(), String> {
    let sha = SHA_BAIXADA.lock().map(|s| s.clone()).unwrap_or_default();
    let saida = Command::new("sha256sum").arg("--").arg(arquivo).output().map_err(|e| e.to_string())?;
    if !sha256_valido(&sha) || !String::from_utf8_lossy(&saida.stdout).starts_with(&sha) {
        return Err("O arquivo baixado não confere com o publicado. Nada foi instalado.".into());
    }
    let st = Command::new("pkexec").args(["apt-get", "install", "-y", "--reinstall"]).arg(arquivo).status().map_err(|e| format!("Não consegui pedir a senha do sistema: {e}"))?;
    if !st.success() {
        return Err("A atualização não foi instalada (senha não confirmada ou outra instalação aberta).".into());
    }
    let _ = std::fs::remove_file(arquivo);
    Command::new("/usr/bin/vindex-desktop").spawn().map_err(|e| format!("Atualizado. Abra o Vlop Clean de novo pelo menu. ({e})"))?;
    std::process::exit(0);
}

/// Instala o que já foi baixado: instalador em silêncio e o Vlop Clean abre de novo sozinho.
#[tauri::command]
async fn instalar_atualizacao_baixada() -> Result<(), String> {
    let arquivo = BAIXADA.lock().map_err(|_| "Estado da atualização indisponível.".to_string())?.clone().ok_or("Ainda não há atualização baixada.")?;
    if !arquivo.is_file() {
        return Err("O arquivo baixado sumiu. Baixe de novo.".into());
    }
    if cfg!(target_os = "linux") {
        return tauri::async_runtime::spawn_blocking(move || instalar_no_linux(&arquivo)).await.map_err(|e| e.to_string())?;
    }
    // reconfere o SHA-256 na hora de instalar: o arquivo pode ter sido trocado depois do download
    let sha = SHA_BAIXADA.lock().map(|s| s.clone()).unwrap_or_default();
    if !sha256_valido(&sha) {
        return Err("Sem o código de conferência (SHA-256) da versão, não instalo. Baixe de novo.".into());
    }
    let atual = std::env::current_exe().map_err(|e| e.to_string())?;
    let roteiro = "$ErrorActionPreference='Stop'; \
        if ((Get-FileHash -Algorithm SHA256 $env:V_SAIDA).Hash -ne $env:V_SHA) { Remove-Item $env:V_SAIDA -Force; exit 3 }; \
        Start-Process -FilePath $env:V_SAIDA -ArgumentList '/S' -Wait; \
        Remove-Item $env:V_SAIDA -Force -ErrorAction SilentlyContinue; \
        Start-Process -FilePath $env:V_APP";
    Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-ExecutionPolicy", "Bypass", "-Command", roteiro])
        .env("V_SAIDA", &arquivo)
        .env("V_SHA", sha.to_uppercase())
        .env("V_APP", &atual)
        .spawn()
        .map_err(|e| format!("Não consegui iniciar a atualização: {e}"))?;
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(20));
        std::process::exit(0);
    });
    Ok(())
}

/// Abre um endereço https no navegador padrão (só https, sem espaços nem aspas).
#[tauri::command]
fn abrir_link(url: String) -> Result<(), String> {
    if !url.starts_with("https://") || url.chars().any(|c| c.is_whitespace() || c == '"' || c == '\'' || c == '<' || c == '>' || c == '^' || c == '&' || c == '|') {
        return Err("Endereço não permitido.".into());
    }
    abrir_com_o_sistema(&url)
}

/// Cria a janelinha de desempenho: fica no fundo, só na área de trabalho, atrás das outras janelas, sem barra do Windows,
/// fora da barra de tarefas e visível em todas as áreas de trabalho (no Linux).
fn criar_widget(app: &tauri::AppHandle) -> Result<(), String> {
    let mut b = tauri::WebviewWindowBuilder::new(app, "widget", tauri::WebviewUrl::App("index.html#widget".into()))
        .title("Vlop Clean · Desempenho")
        .inner_size(460.0, 270.0)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_bottom(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true);
    if let Ok(Some(m)) = app.primary_monitor() {
        let esc = m.scale_factor();
        let x = (m.size().width as f64 / esc) - 460.0 - 24.0;
        b = b.position(x.max(0.0), 24.0);
    }
    b.build().map_err(|e| e.to_string())?;
    Ok(())
}

/// (async de propósito: criar janela em comando síncrono trava no Windows e deixa a janela branca e sem resposta)
/// Liga ou desliga a janelinha de desempenho. Devolve se ficou aberta.
#[tauri::command]
async fn widget_alternar(app: tauri::AppHandle) -> Result<bool, String> {
    use tauri::Manager;
    if let Some(j) = app.get_webview_window("widget") {
        j.close().map_err(|e| e.to_string())?;
        return Ok(false);
    }
    criar_widget(&app)?;
    Ok(true)
}

/// Arquivo que faz o Linux abrir só o widget quando a pessoa entra na sessão (XDG autostart).
#[cfg(target_os = "linux")]
fn arquivo_widget_ao_ligar() -> Result<std::path::PathBuf, String> {
    let base = match std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        Some(v) => std::path::PathBuf::from(v),
        None => std::path::PathBuf::from(std::env::var_os("HOME").ok_or("Não achei a pasta pessoal.")?).join(".config"),
    };
    Ok(base.join("autostart").join("vlop-clean-widget.desktop"))
}

/// Widget abrindo sozinho ao ligar o PC (só no Linux). `ligar`: Some(true) liga, Some(false) desliga, None só consulta. Devolve como ficou.
#[tauri::command]
fn widget_ao_ligar(ligar: Option<bool>) -> Result<bool, String> {
    #[cfg(target_os = "linux")]
    {
        let arq = arquivo_widget_ao_ligar()?;
        match ligar {
            Some(true) => {
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                let exe = exe.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"");
                let texto = format!(
                    "[Desktop Entry]\nType=Application\nName=Vlop Clean (widget)\nComment=Mostra o widget de desempenho ao ligar o computador\nExec=\"{exe}\" --widget\nIcon=vindex-desktop\nTerminal=false\nX-GNOME-Autostart-enabled=true\nX-GNOME-Autostart-Delay=5\n"
                );
                if let Some(pasta) = arq.parent() {
                    std::fs::create_dir_all(pasta).map_err(|e| e.to_string())?;
                }
                std::fs::write(&arq, texto).map_err(|e| e.to_string())?;
                Ok(true)
            }
            Some(false) => {
                if arq.exists() {
                    std::fs::remove_file(&arq).map_err(|e| e.to_string())?;
                }
                Ok(false)
            }
            None => Ok(arq.exists()),
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = ligar;
        Err("Disponível só no Linux por enquanto.".into())
    }
}

#[tauri::command]
fn widget_aberto(app: tauri::AppHandle) -> bool {
    use tauri::Manager;
    app.get_webview_window("widget").is_some()
}

/// Traz a janela principal de volta (ela fica escondida quando o Vlop Clean roda só com o widget).
fn mostrar_principal(app: &tauri::AppHandle) {
    if let Some(j) = app.get_webview_window("main") {
        let _ = j.show();
        let _ = j.unminimize();
        let _ = j.set_focus();
    }
}

fn main() {
    tauri::Builder::default()
        .on_window_event(|janela, evento| {
            // fechar a janela principal: se o widget estiver aberto, o Vlop Clean continua em segundo plano (ícone na bandeja); senão, encerra
            if let tauri::WindowEvent::CloseRequested { api, .. } = evento {
                if janela.label() == "main" {
                    if janela.app_handle().get_webview_window("widget").is_some() {
                        api.prevent_close();
                        let _ = janela.hide();
                    } else {
                        janela.app_handle().exit(0);
                    }
                }
            }
            // fechou o widget com o Vlop Clean escondido: não sobra nada para mostrar, então encerra
            if janela.label() == "widget" && matches!(evento, tauri::WindowEvent::Destroyed) {
                let app = janela.app_handle();
                let escondida = app.get_webview_window("main").map(|m| !m.is_visible().unwrap_or(true)).unwrap_or(true);
                if escondida {
                    app.exit(0);
                }
            }
        })
        .setup(|app| {
            use tauri::menu::{Menu, MenuItem};
            use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
            let abrir = MenuItem::with_id(app, "abrir", "Abrir o Vlop Clean", true, None::<&str>)?;
            let sair = MenuItem::with_id(app, "sair", "Sair do Vlop Clean", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&abrir, &sair])?;
            let mut bandeja = TrayIconBuilder::new()
                .tooltip("Vlop Clean")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, ev| match ev.id.as_ref() {
                    "abrir" => mostrar_principal(app),
                    "sair" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|bandeja, ev| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                        mostrar_principal(bandeja.app_handle());
                    }
                });
            if let Some(icone) = app.default_window_icon() {
                bandeja = bandeja.icon(icone.clone());
            }
            bandeja.build(app)?;
            // aberto ao ligar o PC (`--widget`): mostra só o widget; a janela principal fica escondida e volta pelo ícone da bandeja
            if std::env::args().any(|a| a == "--widget") {
                if let Some(j) = app.get_webview_window("main") {
                    let _ = j.hide();
                }
                if app.get_webview_window("widget").is_none() {
                    criar_widget(app.handle())?;
                }
            }
            Ok(())
        })
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![motor, argumento_inicial, ler_bytes, gravar_bytes, abrir_pasta, abrir_arquivo, abrir_link, instalar_atualizacao, baixar_atualizacao, progresso_atualizacao, instalar_atualizacao_baixada, widget_alternar, widget_aberto, widget_ao_ligar])
        .run(tauri::generate_context!())
        .expect("não foi possível iniciar o Vlop Clean");
}

#[cfg(test)]
mod testes_atualizacao {
    use super::{sha256_valido, url_de_atualizacao_permitida};

    #[test]
    fn so_aceita_a_release_oficial_do_vlop_clean() {
        let arquivo = if cfg!(windows) { "VindexSetup.exe" } else { "Vindex.deb" };
        for repo in ["vlop-clean", "Vindex-"] {
            assert!(url_de_atualizacao_permitida(&format!(
                "https://github.com/tonysantquees95-code/{repo}/releases/download/1.99/{arquivo}"
            )));
        }
        // outro repositório da conta, outro dono, outro arquivo e truques de endereço: recusados
        for url in [
            format!("https://github.com/tonysantquees95-code/royalhub/releases/download/1.99/{arquivo}"),
            format!("https://github.com/outra-pessoa/vlop-clean/releases/download/1.99/{arquivo}"),
            "https://github.com/tonysantquees95-code/vlop-clean/releases/download/1.99/Outro.exe".into(),
            format!("https://github.com/tonysantquees95-code/vlop-clean/releases/download/1.99/{arquivo}?x=1"),
            format!("https://objects.githubusercontent.com/tonysantquees95-code/vlop-clean/releases/download/1.99/{arquivo}"),
            format!("https://github.com/tonysantquees95-code/vlop-clean/releases/download/1.99/{arquivo}").replacen("https", "http", 1),
        ] {
            assert!(!url_de_atualizacao_permitida(&url), "{url}");
        }
    }

    #[test]
    fn sha256_e_obrigatorio() {
        assert!(sha256_valido(&"a".repeat(64)));
        assert!(!sha256_valido(""));
        assert!(!sha256_valido("xyz"));
    }
}
