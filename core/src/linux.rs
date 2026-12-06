//! O que no Windows vem do PowerShell e do registro, no Linux (Mint, Ubuntu e parentes) vem daqui:
//! inicialização (XDG autostart), discos (lsblk e TRIM), placa de vídeo e rede, proteção (firewall e ClamAV) e
//! programas instalados (apt, Flatpak e Snap). Sempre argumentos separados (nunca shell) e o cliente só manda o id.
//! O que precisa de administrador passa pela janela de senha do próprio sistema (pkexec).
//! As funções que interpretam texto são puras e testadas em qualquer sistema.
use crate::desempenho::{Inicializacao, ItemInicio, Volume};
use crate::programas::{Programa, Resto};
use crate::seguranca::{EstadoProtecao, ItemDeProtecao};
use crate::video::Video;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn casa() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).filter(|p| p.is_absolute())
}

fn rodar(programa: &str, args: &[&str]) -> Option<String> {
    let o = Command::new(programa).args(args).env("LC_ALL", "C.UTF-8").output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).to_string())
}

fn existe_comando(nome: &str) -> bool {
    std::env::var_os("PATH").map(|p| std::env::split_paths(&p).any(|d| d.join(nome).is_file())).unwrap_or(false)
}

/// Roda como administrador: o sistema mostra a janela de senha; o Vlop Clean nunca vê a senha.
fn como_administrador(args: &[&str]) -> Result<String, String> {
    let o = Command::new("pkexec").args(args).output().map_err(|e| format!("Não consegui pedir a senha do sistema: {e}"))?;
    match o.status.code() {
        Some(0) => Ok(String::from_utf8_lossy(&o.stdout).to_string()),
        Some(126) | Some(127) => Err("A senha de administrador não foi confirmada. Nada foi alterado.".into()),
        _ => {
            let e: String = String::from_utf8_lossy(&o.stderr).trim().chars().take(300).collect();
            Err(if e.is_empty() { "O sistema não conseguiu fazer isso.".into() } else { e })
        }
    }
}

// ------------------------------------------------------------------ pastas do usuário

/// Lê `~/.config/user-dirs.dirs`: no Linux em português as pastas se chamam "Documentos", "Imagens"…
pub fn pastas_do_usuario(texto: &str, casa: &Path) -> HashMap<String, PathBuf> {
    texto
        .lines()
        .filter_map(|l| {
            let (chave, valor) = l.trim().split_once('=')?;
            let chave = chave.strip_prefix("XDG_")?.strip_suffix("_DIR")?;
            let valor = valor.trim().trim_matches('"');
            let caminho = match valor.strip_prefix("$HOME") {
                Some(r) => casa.join(r.trim_start_matches('/')),
                None => PathBuf::from(valor),
            };
            // pasta desligada aponta para a própria casa
            (caminho.is_absolute() && caminho != casa).then(|| (chave.to_string(), caminho))
        })
        .collect()
}

// ------------------------------------------------------------------ arquivos .desktop

/// Só a seção `[Desktop Entry]`; o nome em português vence o em inglês.
pub fn ler_desktop(texto: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    let mut dentro = false;
    for l in texto.lines().map(str::trim) {
        if l.starts_with('[') {
            dentro = l == "[Desktop Entry]";
        } else if dentro && !l.starts_with('#') {
            if let Some((k, v)) = l.split_once('=') {
                m.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
    }
    if let Some(n) = m.get("Name[pt_BR]").or_else(|| m.get("Name[pt]")).cloned() {
        m.insert("Name".into(), n);
    }
    m
}

fn desktops_em(pasta: &Path) -> Vec<(String, PathBuf, HashMap<String, String>)> {
    let Ok(rd) = fs::read_dir(pasta) else { return Vec::new() };
    rd.filter_map(Result::ok)
        .filter_map(|e| {
            let caminho = e.path();
            let arquivo = e.file_name().to_string_lossy().to_string();
            if !arquivo.ends_with(".desktop") {
                return None;
            }
            let campos = ler_desktop(&fs::read_to_string(&caminho).ok()?);
            Some((arquivo, caminho, campos))
        })
        .collect()
}

// ------------------------------------------------------------------ inicialização

fn pasta_autostart_usuario() -> Option<PathBuf> {
    casa().map(|c| c.join(".config/autostart"))
}

const PROTEGIDOS_NO_INICIO: &[&str] = &[
    "polkit", "keyring", "nm-applet", "network", "bluetooth", "blueman", "pulseaudio", "pipewire", "power", "security", "firewall", "gufw",
    "at-spi", "accessibility", "orca", "xdg-user-dirs", "settings-daemon", "cinnamon", "mintupdate", "update-notifier", "ibus", "fcitx", "spice", "print",
];

fn ligado_no_inicio(c: &HashMap<String, String>) -> bool {
    c.get("Hidden").map(String::as_str) != Some("true") && c.get("X-GNOME-Autostart-enabled").map(String::as_str) != Some("false")
}

/// O item vale para a área de trabalho em uso? (`OnlyShowIn`/`NotShowIn`)
pub fn vale_neste_ambiente(c: &HashMap<String, String>, ambiente: &str) -> bool {
    let atuais: Vec<String> = ambiente.split(':').map(|a| a.trim_start_matches("X-").to_lowercase()).filter(|a| !a.is_empty()).collect();
    if atuais.is_empty() {
        return true;
    }
    let tem = |chave: &str| c.get(chave).map(|v| v.split(';').any(|x| atuais.contains(&x.trim_start_matches("X-").to_lowercase())));
    tem("OnlyShowIn").unwrap_or(true) && !tem("NotShowIn").unwrap_or(false)
}

/// (nome do arquivo, caminho que vale, campos, é do usuário). O arquivo do usuário vence o do sistema.
fn autostart() -> Vec<(String, PathBuf, HashMap<String, String>, bool)> {
    let ambiente = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let mut v: Vec<(String, PathBuf, HashMap<String, String>, bool)> = Vec::new();
    let do_sistema: HashSet<String> = desktops_em(Path::new("/etc/xdg/autostart")).into_iter().map(|x| x.0).collect();
    if let Some(u) = pasta_autostart_usuario() {
        for (a, p, c) in desktops_em(&u) {
            let usuario = !do_sistema.contains(&a);
            v.push((a, p, c, usuario));
        }
    }
    for (a, p, c) in desktops_em(Path::new("/etc/xdg/autostart")) {
        if !v.iter().any(|x| x.0 == a) {
            v.push((a, p, c, false));
        }
    }
    v.retain(|x| vale_neste_ambiente(&x.2, &ambiente) && x.2.get("NoDisplay").map(String::as_str) != Some("true"));
    v
}

/// "Startup finished in 3.1s (kernel) + 1min 2.5s (userspace) = 1min 5.6s" → milissegundos do total.
pub fn tempo_de_boot(saida: &str) -> Option<u64> {
    let total = saida.lines().next()?.rsplit_once('=')?.1;
    let mut ms = 0f64;
    for p in total.split_whitespace() {
        let (fator, n) = if let Some(n) = p.strip_suffix("min") {
            (60_000.0, n)
        } else if let Some(n) = p.strip_suffix("ms") {
            (1.0, n)
        } else if let Some(n) = p.strip_suffix('s') {
            (1000.0, n)
        } else if let Some(n) = p.strip_suffix('h') {
            (3_600_000.0, n)
        } else {
            continue;
        };
        ms += n.parse::<f64>().ok()? * fator;
    }
    (ms > 0.0).then(|| ms.round() as u64)
}

pub fn inicializacao() -> Inicializacao {
    let boot = rodar("systemd-analyze", &["time"]).and_then(|s| tempo_de_boot(&s));
    let mut itens: Vec<ItemInicio> = autostart()
        .into_iter()
        .map(|(arquivo, _, c, usuario)| {
            let comando = c.get("Exec").cloned().unwrap_or_default();
            let nome = c.get("Name").cloned().unwrap_or_else(|| arquivo.clone());
            let alvo = format!("{arquivo} {nome} {comando}").to_lowercase();
            let local = if usuario { "xdg_usuario" } else { "xdg_sistema" };
            ItemInicio {
                id: format!("{local}|{arquivo}"),
                protegido: PROTEGIDOS_NO_INICIO.iter().any(|p| alvo.contains(p)),
                impacto: "nao_medido".into(),
                atraso_ms: None,
                origem: if usuario { "usuário".into() } else { "sistema".into() },
                ligado: ligado_no_inicio(&c),
                nome,
                comando,
                local: local.into(),
            }
        })
        .collect();
    itens.sort_by(|a, b| a.protegido.cmp(&b.protegido).then_with(|| a.nome.to_lowercase().cmp(&b.nome.to_lowercase())));
    Inicializacao {
        suportado: true,
        boot_ms: boot,
        boot_quando: None,
        historico_ms: boot.into_iter().collect(),
        itens,
        economia_possivel_ms: 0,
        nota: "O Linux não mede o tempo de cada programa; por isso o impacto aparece como “não medido”.".into(),
    }
}

/// Reescreve o `.desktop` ligando ou desligando o início automático, sem mexer no resto.
pub fn com_inicio(texto: &str, ligado: bool) -> String {
    let mut saida = Vec::new();
    let mut dentro = false;
    for l in texto.lines() {
        let t = l.trim();
        if t.starts_with('[') {
            dentro = t == "[Desktop Entry]";
            saida.push(l.to_string());
            if dentro {
                saida.push(format!("Hidden={}", !ligado));
                saida.push(format!("X-GNOME-Autostart-enabled={ligado}"));
            }
            continue;
        }
        if dentro && (t.starts_with("Hidden=") || t.starts_with("X-GNOME-Autostart-enabled=")) {
            continue;
        }
        saida.push(l.to_string());
    }
    saida.join("\n") + "\n"
}

/// Grava só em `~/.config/autostart`: o arquivo do sistema nunca muda e dá para religar a qualquer hora.
pub fn definir_inicio(local: &str, nome: &str, ligado: bool) -> Result<String, String> {
    let (arquivo, origem, campos, _) = autostart()
        .into_iter()
        .find(|(a, _, c, u)| (if *u { "xdg_usuario" } else { "xdg_sistema" }) == local && c.get("Name").unwrap_or(a) == nome)
        .ok_or("Esse programa não está mais na lista de inicialização.")?;
    let pasta = pasta_autostart_usuario().ok_or("Não achei a sua pasta pessoal.")?;
    fs::create_dir_all(&pasta).map_err(|e| format!("Não consegui criar a pasta de inicialização: {e}"))?;
    let texto = fs::read_to_string(origem).map_err(|e| format!("Não consegui ler o item: {e}"))?;
    fs::write(pasta.join(&arquivo), com_inicio(&texto, ligado)).map_err(|e| format!("Não consegui gravar: {e}"))?;
    let nome = campos.get("Name").cloned().unwrap_or(arquivo);
    Ok(format!("{nome} {} no início do sistema.", if ligado { "volta a iniciar" } else { "não inicia mais" }))
}

// ------------------------------------------------------------------ discos

/// `lsblk -J -b -o MOUNTPOINT,FSTYPE,LABEL,ROTA,FSSIZE,FSAVAIL`. A "letra" de cada volume é o ponto de montagem.
pub fn montar_volumes(json: &str) -> Vec<Volume> {
    fn andar(v: &serde_json::Value, saida: &mut Vec<Volume>) {
        let texto = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let numero = |k: &str| v.get(k).and_then(|x| x.as_u64().or_else(|| x.as_str().and_then(|s| s.parse().ok()))).unwrap_or(0);
        let ponto = texto("mountpoint");
        let de_fora = ponto.is_empty() || !ponto.starts_with('/') || ["/boot", "/snap", "/var/snap"].iter().any(|p| ponto.starts_with(p)) || texto("fstype") == "squashfs";
        if !de_fora && numero("fssize") > 0 && !saida.iter().any(|x| x.letra == ponto) {
            let gira = v.get("rota").map(|r| r.as_bool().unwrap_or_else(|| r.as_str() == Some("1")));
            let tipo = match gira {
                Some(true) => "HDD",
                Some(false) => "SSD",
                None => "Desconhecido",
            };
            saida.push(Volume { letra: ponto, rotulo: texto("label"), sistema_arquivos: texto("fstype"), total: numero("fssize"), livre: numero("fsavail"), tipo: tipo.into() });
        }
        for f in v.get("children").and_then(|c| c.as_array()).into_iter().flatten() {
            andar(f, saida);
        }
    }
    let mut saida = Vec::new();
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    for d in v.get("blockdevices").and_then(|c| c.as_array()).into_iter().flatten() {
        andar(d, &mut saida);
    }
    saida
}

pub fn volumes() -> Result<Vec<Volume>, String> {
    let saida = rodar("lsblk", &["-J", "-b", "-o", "MOUNTPOINT,FSTYPE,LABEL,ROTA,FSSIZE,FSAVAIL"]).ok_or("Não consegui ler os discos (lsblk).")?;
    Ok(montar_volumes(&saida))
}

pub fn decidir_disco(tipo: &str) -> (&'static str, &'static str) {
    match tipo {
        "SSD" => ("trim", "SSD não se desfragmenta. O TRIM avisa o SSD o que está livre; o sistema pede a sua senha."),
        _ => ("nada", "No Linux os discos (ext4 e parentes) quase não fragmentam: não há o que desfragmentar."),
    }
}

/// TRIM de um volume que está na lista (o caminho nunca vem de fora sem conferência).
pub fn trim(ponto: &str) -> Result<(), String> {
    if !volumes()?.iter().any(|v| v.letra == ponto) {
        return Err("Esse disco não está na lista do computador.".into());
    }
    como_administrador(&["fstrim", ponto]).map(|_| ())
}

// ------------------------------------------------------------------ vídeo e rede

/// Linha do `xrandr --current` marcada com `*`: "   1366x768     60.00*+  47.99" → (resolução, Hz).
pub fn tela_do_xrandr(saida: &str) -> Option<(String, u32)> {
    saida.lines().filter(|l| l.contains('*')).find_map(|l| {
        let mut p = l.split_whitespace();
        let (w, h) = p.next()?.split_once('x')?;
        let hz = p.find(|x| x.contains('*'))?.replace(['*', '+'], "").parse::<f32>().ok()?;
        Some((format!("{}×{}", w.parse::<u32>().ok()?, h.trim_end_matches('i').parse::<u32>().ok()?), hz.round() as u32))
    })
}

/// Placa de vídeo na saída do `lspci -mm`.
pub fn gpu_do_lspci(saida: &str) -> String {
    let placas: Vec<String> = saida
        .lines()
        .filter(|l| ["\"VGA compatible controller\"", "\"3D controller\"", "\"Display controller\""].iter().any(|c| l.contains(c)))
        .filter_map(|l| {
            let c: Vec<&str> = l.split('"').skip(1).step_by(2).collect();
            let fabricante = c.get(1)?.replace(" Corporation", "").replace("Advanced Micro Devices, Inc. [AMD/ATI]", "AMD");
            Some(format!("{fabricante} {}", c.get(2)?))
        })
        .collect();
    // a dedicada vem na frente da integrada Intel
    placas.iter().find(|p| !p.starts_with("Intel")).or_else(|| placas.first()).cloned().unwrap_or_default()
}

/// Interface da rota padrão em `/proc/net/route`.
pub fn interface_padrao(rotas: &str) -> Option<String> {
    rotas.lines().skip(1).find_map(|l| {
        let mut p = l.split_whitespace();
        let (i, destino) = (p.next()?, p.next()?);
        (destino == "00000000").then(|| i.to_string())
    })
}

/// Qualidade do Wi-Fi em `/proc/net/wireless` (o máximo do kernel é 70).
pub fn sinal_wifi(texto: &str, interface: &str) -> Option<u32> {
    let l = texto.lines().find(|l| l.trim_start().starts_with(&format!("{interface}:")))?;
    let q: f32 = l.split_whitespace().nth(2)?.trim_end_matches('.').parse().ok()?;
    Some((q * 100.0 / 70.0).round().clamp(0.0, 100.0) as u32)
}

fn numero_de(caminho: PathBuf) -> Option<u64> {
    fs::read_to_string(caminho).ok()?.trim().parse().ok()
}

pub fn video() -> Video {
    let mut v = Video { suportado: true, ..Default::default() };
    v.gpu_nome = rodar("lspci", &["-mm"]).map(|s| gpu_do_lspci(&s)).unwrap_or_default();
    if let Some((res, hz)) = rodar("xrandr", &["--current"]).and_then(|s| tela_do_xrandr(&s)) {
        v.resolucao = Some(res);
        v.taxa_hz = Some(hz);
    }
    // AMD publica o uso e a memória da placa no /sys
    for placa in ["card0", "card1"] {
        let d = PathBuf::from("/sys/class/drm").join(placa).join("device");
        if let Some(uso) = numero_de(d.join("gpu_busy_percent")) {
            v.gpu_uso = Some(uso.min(100) as f32);
            v.vram_usada = numero_de(d.join("mem_info_vram_used"));
            v.vram_total = numero_de(d.join("mem_info_vram_total"));
        }
    }
    if let Some((nome, temp, uso, usada, total)) = rodar("nvidia-smi", &["--query-gpu=name,temperature.gpu,utilization.gpu,memory.used,memory.total", "--format=csv,noheader,nounits"])
        .and_then(|s| s.lines().find_map(crate::video::linha_nvidia))
    {
        v.gpu_nome = nome;
        v.gpu_temp = Some(temp);
        v.gpu_uso = Some(uso.clamp(0.0, 100.0));
        v.vram_usada = Some(usada);
        v.vram_total = Some(total);
    }
    if let Some(i) = fs::read_to_string("/proc/net/route").ok().and_then(|r| interface_padrao(&r)) {
        let base = PathBuf::from("/sys/class/net").join(&i);
        let wifi = base.join("wireless").exists();
        v.rede_tipo = Some(if wifi { "Wi-Fi" } else { "Cabo" }.into());
        v.rede_nome = rodar("iwgetid", &["-r"]).map(|s| s.trim().to_string()).filter(|s| wifi && !s.is_empty()).or_else(|| Some(i.clone()));
        v.rede_mbps = numero_de(base.join("speed")).filter(|m| *m > 0).map(|m| m as u32);
        if wifi {
            v.sinal = fs::read_to_string("/proc/net/wireless").ok().and_then(|t| sinal_wifi(&t, &i));
        }
        v.ping_ms = rodar("ping", &["-c", "1", "-W", "1", "1.1.1.1"]).and_then(|s| s.split("time=").nth(1)?.split_whitespace().next()?.parse::<f32>().ok()).map(|p| p.round() as u32);
    }
    v
}

// ------------------------------------------------------------------ proteção

/// `/etc/ufw/ufw.conf` é legível sem administrador.
pub fn ufw_ligado(conf: &str) -> Option<bool> {
    conf.lines().find_map(|l| l.trim().strip_prefix("ENABLED=")).map(|v| v.trim().eq_ignore_ascii_case("yes"))
}

pub fn estado_protecao() -> EstadoProtecao {
    let item = |rotulo: &str, ok: Option<bool>, detalhe: &str| ItemDeProtecao { rotulo: rotulo.into(), ok, detalhe: detalhe.into(), config: None };
    let mut itens = Vec::new();
    if rodar("systemctl", &["is-active", "firewalld"]).map(|s| s.trim() == "active").unwrap_or(false) {
        itens.push(item("Firewall (firewalld)", Some(true), ""));
    } else {
        let ufw = fs::read_to_string("/etc/ufw/ufw.conf").ok().and_then(|t| ufw_ligado(&t));
        let detalhe = match ufw {
            Some(false) => "Desligado. Ligue em Menu › Configuração do Firewall.",
            None => "Não achei o firewall UFW neste computador.",
            _ => "",
        };
        itens.push(item("Firewall (UFW)", ufw, detalhe));
    }
    let nota = if existe_comando("clamscan") {
        itens.push(item("Antivírus ClamAV instalado", Some(true), "Varre quando você pede; não vigia em tempo real."));
        String::new()
    } else {
        "No Linux não há antivírus de fábrica. Para as varreduras daqui, instale o ClamAV (sudo apt install clamav).".into()
    };
    EstadoProtecao { suportado: true, nota, itens: Some(itens), ..Default::default() }
}

pub fn varrer_com_clamav(pasta: Option<&Path>) -> Result<String, String> {
    if !existe_comando("clamscan") {
        return Err("O ClamAV não está instalado. No terminal: sudo apt install clamav".into());
    }
    let alvo = match pasta {
        Some(p) => p.to_path_buf(),
        None => casa().map(|c| {
            let dirs = fs::read_to_string(c.join(".config/user-dirs.dirs")).unwrap_or_default();
            pastas_do_usuario(&dirs, &c).remove("DOWNLOAD").unwrap_or_else(|| c.join("Downloads"))
        }).ok_or("Não achei a sua pasta pessoal.")?,
    };
    if !alvo.is_dir() {
        return Err("A pasta não existe.".into());
    }
    let o = Command::new("clamscan").args(["-r", "--infected", "--no-summary", "--"]).arg(&alvo).output().map_err(|e| format!("Não consegui chamar o ClamAV: {e}"))?;
    match o.status.code() {
        Some(0) => Ok(format!("Varredura concluída em {}: nenhuma ameaça encontrada.", alvo.display())),
        Some(1) => {
            let achados: Vec<String> = String::from_utf8_lossy(&o.stdout).lines().take(5).map(String::from).collect();
            Ok(format!("O ClamAV apontou ameaça(s): {}", achados.join(" · ")))
        }
        _ => Err("O ClamAV não terminou a varredura (as definições de vírus podem ainda estar baixando).".into()),
    }
}

/// Linhas que toda instalação do Linux traz no `hosts` e não são redirecionamento de ninguém.
pub fn linha_padrao_do_hosts(ip: &str, host: &str) -> bool {
    ip == "127.0.1.1" || host.starts_with("ip6-")
}

// ------------------------------------------------------------------ programas

/// Pacotes que, se saírem, levam a área de trabalho ou o sistema junto.
pub fn pacote_essencial(p: &str) -> bool {
    let p = p.split(':').next().unwrap_or(p);
    const EXATOS: &[&str] = &["vindex", "apt", "dpkg", "sudo", "bash", "dash", "coreutils", "systemd", "init", "grub-common", "network-manager", "policykit-1", "polkitd", "pkexec", "xorg", "lightdm", "slick-greeter", "gdm3", "sddm", "nemo", "nautilus", "thunar", "muffin", "mutter", "mint-meta-core", "ubuntu-desktop", "ubuntu-minimal", "libc6", "python3", "synaptic", "mintupdate", "mintinstall", "gnome-shell", "xfce4-session", "xfwm4", "plasma-desktop"];
    EXATOS.contains(&p) || ["mint-meta", "cinnamon", "linux-image", "linux-headers", "linux-generic", "systemd-", "grub-", "libc", "xserver-", "mintsystem", "ubuntu-desktop", "xubuntu-desktop", "xfce4-panel"].iter().any(|x| p.starts_with(x))
}

/// Pacotes que o `apt-get -s remove` diz que vai tirar (linhas "Remv nome [versão]").
pub fn removidos_na_simulacao(saida: &str) -> Vec<String> {
    saida.lines().filter_map(|l| l.strip_prefix("Remv ")).filter_map(|l| l.split_whitespace().next()).map(String::from).collect()
}

fn nome_de_pacote_valido(p: &str) -> bool {
    !p.is_empty() && p.starts_with(|c: char| c.is_ascii_alphanumeric()) && p.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_' | ':'))
}

/// `dpkg -S a b c` → caminho → pacote.
pub fn donos_dos_arquivos(saida: &str) -> HashMap<String, String> {
    saida.lines().filter_map(|l| {
        let (pacote, caminho) = l.split_once(": ")?;
        Some((caminho.trim().to_string(), pacote.split(',').next()?.split(':').next()?.trim().to_string()))
    }).collect()
}

fn base64(dados: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(dados.len().div_ceil(3) * 4);
    for b in dados.chunks(3) {
        let n = (u32::from(b[0]) << 16) | (u32::from(*b.get(1).unwrap_or(&0)) << 8) | u32::from(*b.get(2).unwrap_or(&0));
        for i in 0..4 {
            s.push(if i <= b.len() { A[((n >> (18 - 6 * i)) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

/// Ícone PNG pequeno do programa (os temas guardam em pastas por tamanho).
fn icone(nome: &str) -> Option<String> {
    if nome.is_empty() {
        return None;
    }
    let direto = PathBuf::from(nome);
    let mut tentativas = vec![];
    if direto.is_absolute() {
        tentativas.push(direto);
    } else if !nome.contains('/') {
        let mut bases = vec![PathBuf::from("/usr/share/icons/hicolor"), PathBuf::from("/var/lib/flatpak/exports/share/icons/hicolor")];
        bases.extend(casa().map(|c| c.join(".local/share/icons/hicolor")));
        for b in bases {
            for t in ["48x48", "64x64", "96x96", "128x128", "256x256"] {
                tentativas.push(b.join(t).join("apps").join(format!("{nome}.png")));
            }
        }
        tentativas.push(PathBuf::from(format!("/usr/share/pixmaps/{nome}.png")));
    }
    let achado = tentativas.into_iter().find(|p| p.extension().map(|e| e == "png").unwrap_or(false) && fs::metadata(p).map(|m| m.is_file() && m.len() < 80_000).unwrap_or(false))?;
    fs::read(achado).ok().map(|d| base64(&d))
}

fn data_de(caminho: &Path) -> String {
    let Some(s) = fs::metadata(caminho).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()) else { return String::new() };
    // dias desde 1970 → ano-mês-dia (calendário gregoriano)
    let z = (s.as_secs() / 86400) as i64 + 719468;
    let era = z / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    format!("{:04}-{m:02}-{d:02}", yoe + era * 400 + i64::from(m <= 2))
}

fn programa(id: String, nome: String, editora: String, versao: String, bytes: u64, instalado_em: String, local: String, ic: Option<String>) -> Programa {
    Programa { id, nome, editora, versao, bytes, instalado_em, local, sistema: false, silencioso: false, icone: ic }
}

/// Programas com atalho no menu: os do apt (menos os essenciais), os Flatpak e os Snap.
pub fn listar_programas() -> Vec<Programa> {
    let visivel = |c: &HashMap<String, String>| c.get("Type").map(String::as_str) == Some("Application") && c.get("NoDisplay").map(String::as_str) != Some("true") && c.get("Hidden").map(String::as_str) != Some("true");
    let mut lista: Vec<Programa> = Vec::new();
    let mut vistos = HashSet::new();

    let apt: Vec<_> = desktops_em(Path::new("/usr/share/applications")).into_iter().filter(|x| visivel(&x.2)).collect();
    if !apt.is_empty() {
        let mut args: Vec<String> = vec!["-S".into()];
        args.extend(apt.iter().map(|x| x.1.to_string_lossy().to_string()));
        // o dpkg devolve erro se algum atalho não for de pacote, mas lista os outros
        let saida = Command::new("dpkg").args(&args).env("LC_ALL", "C.UTF-8").output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
        let donos = donos_dos_arquivos(&saida);
        let dados = rodar("dpkg-query", &["-W", "-f", "${Package}\t${Version}\t${Installed-Size}\t${Maintainer}\n"]).unwrap_or_default();
        let dados: HashMap<&str, Vec<&str>> = dados.lines().filter_map(|l| l.split_once('\t')).map(|(p, r)| (p, r.split('\t').collect())).collect();
        for (_, caminho, c) in &apt {
            let Some(pacote) = donos.get(&*caminho.to_string_lossy()) else { continue };
            if pacote_essencial(pacote) || !vistos.insert(pacote.clone()) {
                continue;
            }
            let d = dados.get(pacote.as_str());
            let campo = |i: usize| d.and_then(|d| d.get(i)).copied().unwrap_or("").to_string();
            let editora = campo(2).split('<').next().unwrap_or("").trim().to_string();
            lista.push(programa(
                format!("apt:{pacote}"), c.get("Name").cloned().unwrap_or_else(|| pacote.clone()), editora, campo(0),
                campo(1).parse::<u64>().unwrap_or(0) * 1024, data_de(Path::new(&format!("/var/lib/dpkg/info/{pacote}.list"))), String::new(),
                icone(c.get("Icon").map(String::as_str).unwrap_or("")),
            ));
        }
    }

    let mut flatpaks = vec![PathBuf::from("/var/lib/flatpak/exports/share/applications")];
    flatpaks.extend(casa().map(|c| c.join(".local/share/flatpak/exports/share/applications")));
    for pasta in flatpaks {
        for (arquivo, caminho, c) in desktops_em(&pasta) {
            let app = arquivo.trim_end_matches(".desktop").to_string();
            if !visivel(&c) || !vistos.insert(format!("flatpak:{app}")) {
                continue;
            }
            lista.push(programa(format!("flatpak:{app}"), c.get("Name").cloned().unwrap_or_else(|| app.clone()), "Flatpak".into(), String::new(), 0, data_de(&caminho), String::new(), icone(c.get("Icon").map(String::as_str).unwrap_or(""))));
        }
    }
    for (arquivo, caminho, c) in desktops_em(Path::new("/var/lib/snapd/desktop/applications")) {
        let snap = arquivo.split('_').next().unwrap_or("").to_string();
        if !visivel(&c) || snap.is_empty() || !vistos.insert(format!("snap:{snap}")) {
            continue;
        }
        lista.push(programa(format!("snap:{snap}"), c.get("Name").cloned().unwrap_or_else(|| snap.clone()), "Snap".into(), String::new(), 0, data_de(&caminho), String::new(), icone(c.get("Icon").map(String::as_str).unwrap_or(""))));
    }
    lista.sort_by(|a, b| a.nome.to_lowercase().cmp(&b.nome.to_lowercase()));
    lista
}

/// Desinstala pelo gerenciador certo. No apt, simula antes e recusa se for levar parte do sistema junto.
pub fn desinstalar(id: &str) -> Result<(), String> {
    let (tipo, nome) = id.split_once(':').ok_or("Programa inválido.")?;
    if !nome_de_pacote_valido(nome) {
        return Err("Programa inválido.".into());
    }
    match tipo {
        "apt" => {
            let sim = rodar("apt-get", &["-s", "remove", "--", nome]).ok_or("O gerenciador de pacotes não conseguiu simular a remoção. Talvez outra instalação esteja aberta.")?;
            let saem = removidos_na_simulacao(&sim);
            if let Some(p) = saem.iter().find(|p| pacote_essencial(p)) {
                return Err(format!("Não vou desinstalar: junto sairia “{p}”, que faz parte do sistema."));
            }
            if saem.len() > 12 {
                return Err(format!("Não vou desinstalar por aqui: sairiam {} pacotes junto. Use o Gerenciador de Aplicativos para conferir.", saem.len()));
            }
            como_administrador(&["apt-get", "remove", "-y", "--", nome]).map(|_| ())
        }
        "flatpak" => {
            let o = Command::new("flatpak").args(["uninstall", "-y", "--noninteractive", "--", nome]).output().map_err(|e| format!("Não consegui chamar o Flatpak: {e}"))?;
            if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().chars().take(300).collect()) }
        }
        "snap" => como_administrador(&["snap", "remove", nome]).map(|_| ()),
        _ => Err("Programa inválido.".into()),
    }
}

/// Pastas que o programa deixou na sua pasta pessoal (só o que estiver direto dentro das pastas de dados).
pub fn restos_em(casa: &Path, p: &Programa) -> Vec<PathBuf> {
    const PROTEGIDAS: &[&str] = &["autostart", "fontconfig", "thumbnails", "applications", "icons", "themes", "fonts", "trash", "keyrings", "flatpak", "dconf", "gtk-3.0", "gtk-4.0", "pulse", "mime", "systemd", "cinnamon", "nemo"];
    let Some((tipo, id)) = p.id.split_once(':') else { return Vec::new() };
    let mut nomes = vec![id.to_string(), p.nome.clone(), p.nome.to_lowercase()];
    nomes.retain(|n| n.len() >= 3 && !n.contains(['/', '\\']) && !n.starts_with('.') && !PROTEGIDAS.contains(&n.to_lowercase().as_str()));
    let mut v = Vec::new();
    if tipo == "flatpak" && nome_de_pacote_valido(id) {
        v.push(casa.join(".var/app").join(id));
    } else {
        for base in [".config", ".cache", ".local/share"] {
            for n in &nomes {
                v.push(casa.join(base).join(n));
            }
        }
    }
    let mut vistos = HashSet::new();
    v.retain(|c| vistos.insert(c.clone()) && fs::symlink_metadata(c).map(|m| m.is_dir()).unwrap_or(false));
    v
}

pub fn procurar_restos(p: &Programa) -> Vec<Resto> {
    let Some(c) = casa() else { return Vec::new() };
    restos_em(&c, p)
        .into_iter()
        .map(|d| {
            let bytes = walkdir::WalkDir::new(&d).into_iter().filter_map(Result::ok).filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum();
            Resto { caminho: d.to_string_lossy().to_string(), bytes, tipo: "pasta".into() }
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    // caminhos que começam com / só são completos no Linux; no Windows este teste não vale
    #[cfg(unix)]
    #[test]
    fn pastas_em_portugues() {
        let m = pastas_do_usuario("# x\nXDG_DOWNLOAD_DIR=\"$HOME/Transferências\"\nXDG_MUSIC_DIR=\"$HOME/\"\nXDG_DOCUMENTS_DIR=\"/dados/Docs\"\n", Path::new("/home/a"));
        assert_eq!(m["DOWNLOAD"], PathBuf::from("/home/a/Transferências"));
        assert_eq!(m["DOCUMENTS"], PathBuf::from("/dados/Docs"));
        assert!(!m.contains_key("MUSIC"));
    }

    #[test]
    fn desktop_ligar_e_desligar_inicio() {
        let t = "[Desktop Entry]\nName=Chat\nName[pt_BR]=Bate-papo\nExec=chat\nOnlyShowIn=X-Cinnamon;\n[Desktop Action x]\nName=Outro\n";
        let c = ler_desktop(t);
        assert_eq!(c["Name"], "Bate-papo");
        assert!(ligado_no_inicio(&c) && vale_neste_ambiente(&c, "X-Cinnamon") && !vale_neste_ambiente(&c, "XFCE"));
        let desligado = com_inicio(t, false);
        assert!(!ligado_no_inicio(&ler_desktop(&desligado)));
        let religado = com_inicio(&desligado, true);
        assert!(ligado_no_inicio(&ler_desktop(&religado)));
        assert_eq!(religado.matches("Hidden=").count(), 1);
        assert!(religado.contains("[Desktop Action x]"));
    }

    #[test]
    fn boot_do_systemd() {
        assert_eq!(tempo_de_boot("Startup finished in 3.5s (kernel) + 21.5s (userspace) = 25.0s\ngraphical.target reached after 20s"), Some(25_000));
        assert_eq!(tempo_de_boot("Startup finished in 1s (kernel) = 1min 2.500s"), Some(62_500));
        assert_eq!(tempo_de_boot("Bootup is not yet finished"), None);
    }

    #[test]
    fn discos_do_lsblk() {
        let j = r#"{"blockdevices":[{"mountpoint":null,"rota":false,"children":[{"mountpoint":"/boot/efi","fstype":"vfat","rota":false,"fssize":100,"fsavail":50},{"mountpoint":"/","fstype":"ext4","label":null,"rota":false,"fssize":"1000","fsavail":400}]},{"mountpoint":"/mnt/dados","fstype":"ext4","rota":"1","fssize":2000,"fsavail":10},{"mountpoint":"/snap/core/1","fstype":"squashfs","rota":false,"fssize":5,"fsavail":0}]}"#;
        let v = montar_volumes(j);
        assert_eq!(v.iter().map(|x| (x.letra.as_str(), x.tipo.as_str(), x.total)).collect::<Vec<_>>(), vec![("/", "SSD", 1000), ("/mnt/dados", "HDD", 2000)]);
        assert_eq!(decidir_disco("SSD").0, "trim");
        assert_eq!(decidir_disco("HDD").0, "nada");
    }

    #[test]
    fn tela_placa_e_rede() {
        assert_eq!(tela_do_xrandr("Screen 0\neDP-1 connected\n   1366x768      60.00*+  47.9\n   1280x720 60.0"), Some(("1366×768".into(), 60)));
        let l = "00:02.0 \"VGA compatible controller\" \"Intel Corporation\" \"HD Graphics 4000\" -r09\n01:00.0 \"3D controller\" \"NVIDIA Corporation\" \"GF117M\"\n00:1f.3 \"SMBus\" \"Intel Corporation\" \"x\"";
        assert_eq!(gpu_do_lspci(l), "NVIDIA GF117M");
        assert_eq!(interface_padrao("Iface\tDestination\nwlp2s0\t00000000\t0101A8C0\n"), Some("wlp2s0".into()));
        assert_eq!(sinal_wifi(" wlp2s0: 0000   49.  -61.  -256\n", "wlp2s0"), Some(70));
        assert_eq!(ufw_ligado("# a\nENABLED=yes\n"), Some(true));
        assert!(linha_padrao_do_hosts("127.0.1.1", "meu-pc") && !linha_padrao_do_hosts("1.2.3.4", "banco.com"));
    }

    #[test]
    fn nunca_tira_o_sistema() {
        for p in ["cinnamon", "mint-meta-cinnamon", "linux-image-6.8.0", "apt", "libc6:amd64", "xserver-xorg", "vindex", "nemo"] {
            assert!(pacote_essencial(p), "{p}");
        }
        assert!(!pacote_essencial("vlc") && !pacote_essencial("gimp"));
        assert_eq!(removidos_na_simulacao("Reading...\nRemv vlc [3.0]\nRemv vlc-bin [3.0]\nInst x"), vec!["vlc", "vlc-bin"]);
        assert!(!nome_de_pacote_valido("-y") && !nome_de_pacote_valido("a;rm") && nome_de_pacote_valido("g++"));
        assert!(desinstalar("apt:-oAPT::x").is_err() && desinstalar("sh:vlc").is_err());
        assert_eq!(donos_dos_arquivos("vlc-bin: /usr/share/applications/vlc.desktop\n")["/usr/share/applications/vlc.desktop"], "vlc-bin");
    }

    #[test]
    fn restos_so_nas_pastas_de_dados() {
        let t = tempfile::tempdir().unwrap();
        for d in [".config/vlc", ".cache/vlc", ".config/autostart"] {
            fs::create_dir_all(t.path().join(d)).unwrap();
        }
        let p = programa("apt:vlc".into(), "autostart".into(), String::new(), String::new(), 0, String::new(), String::new(), None);
        let r = restos_em(t.path(), &p);
        assert_eq!(r.len(), 2);
        assert!(r.iter().all(|c| c.ends_with("vlc")));
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
    }
}
