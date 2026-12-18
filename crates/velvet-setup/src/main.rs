#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use anyhow::{Context, Result, bail};
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Vec2};
use velvet_core::updater::{DEFAULT_GITHUB_REPO, UpdateCheckOutcome, check_latest_release, release_download_url};

const BG_COLOR: Color32 = Color32::from_rgb(8, 8, 11);
const TRACK_COLOR: Color32 = Color32::from_rgb(28, 28, 34);
const ACCENT_COLOR: Color32 = Color32::from_rgb(229, 9, 20);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(245, 245, 247);
const TEXT_MUTED: Color32 = Color32::from_rgb(154, 156, 166);

enum SetupEvent {
    Status { text: String, progress: f32 },
    Done { exe_path: PathBuf },
    Failed(String),
}

fn install_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Velvet")
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--uninstall") {
        let _ = run_uninstall(&install_dir());
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Velvet Installer")
            .with_inner_size([440.0, 240.0])
            .with_resizable(false)
            .with_maximize_button(false),
        ..Default::default()
    };

    eframe::run_native(
        "Velvet Installer",
        options,
        Box::new(|cc| Ok(Box::new(SetupApp::new(cc.egui_ctx.clone())))),
    )
}

struct SetupApp {
    status: String,
    progress: f32,
    error: Option<String>,
    rx: Receiver<SetupEvent>,
}

impl SetupApp {
    fn new(ctx: egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let res = match rt {
                Ok(rt) => rt.block_on(run_install(&tx, &ctx)),
                Err(e) => Err(anyhow::anyhow!("Failed to start installer runtime: {e}")),
            };
            if let Err(err) = res {
                let _ = tx.send(SetupEvent::Failed(err.to_string()));
                ctx.request_repaint();
            }
        });

        Self {
            status: "Preparing Velvet installation...".to_owned(),
            progress: 0.05,
            error: None,
            rx,
        }
    }
}

impl eframe::App for SetupApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                SetupEvent::Status { text, progress } => {
                    self.status = text;
                    self.progress = progress.clamp(0.0, 1.0);
                }
                SetupEvent::Done { exe_path } => {
                    let _ = launch_installed_app(&exe_path);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                SetupEvent::Failed(err) => {
                    self.error = Some(err);
                }
            }
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG_COLOR).inner_margin(28.0))
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(18.0);
                    ui.label(
                        egui::RichText::new("VELVET")
                            .size(28.0)
                            .strong()
                            .color(ACCENT_COLOR),
                    );
                    ui.add_space(22.0);

                    if let Some(ref err) = self.error {
                        ui.label(
                            egui::RichText::new("Installation failed")
                                .size(15.0)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(err)
                                .size(12.5)
                                .color(TEXT_MUTED),
                        );
                        ui.add_space(16.0);
                        if ui.button("Close").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    } else {
                        ui.label(
                            egui::RichText::new(&self.status)
                                .size(14.0)
                                .color(TEXT_PRIMARY),
                        );
                        ui.add_space(18.0);

                        let bar_w = 340.0;
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(bar_w, 6.0), egui::Sense::hover());
                        let painter = ui.painter();
                        painter.rect_filled(rect, CornerRadius::same(3), TRACK_COLOR);
                        let fill_w = (rect.width() * self.progress).max(8.0);
                        let fill_rect = Rect::from_min_size(
                            Pos2::new(rect.left(), rect.top()),
                            Vec2::new(fill_w, rect.height()),
                        );
                        painter.rect_filled(fill_rect, CornerRadius::same(3), ACCENT_COLOR);
                    }
                });
            });

        if self.error.is_none() {
            ctx.request_repaint_after(std::time::Duration::from_millis(40));
        }
    }
}

async fn run_install(tx: &mpsc::Sender<SetupEvent>, ctx: &egui::Context) -> Result<()> {
    let send_status = |text: &str, progress: f32| {
        let _ = tx.send(SetupEvent::Status {
            text: text.to_owned(),
            progress,
        });
        ctx.request_repaint();
    };

    send_status("Checking latest Velvet release...", 0.08);
    let tag = match check_latest_release(DEFAULT_GITHUB_REPO, "0.0.0", true).await? {
        UpdateCheckOutcome::UpdateAvailable { latest_tag, .. } => latest_tag,
        _ => format!("v{}", env!("CARGO_PKG_VERSION")),
    };
    let clean_ver = tag.trim().trim_start_matches(['v', 'V']).to_owned();
    let zip_name = format!("Velvet-{clean_ver}-win64-portable.zip");
    let download_url = release_download_url(DEFAULT_GITHUB_REPO, &tag, &zip_name);

    send_status(&format!("Downloading Velvet v{clean_ver}..."), 0.14);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(180))
        .build()
        .context("Failed to create HTTP client")?;
    let mut resp = client
        .get(&download_url)
        .header(
            reqwest::header::USER_AGENT,
            format!("velvet-setup/{}", env!("CARGO_PKG_VERSION")),
        )
        .send()
        .await
        .with_context(|| format!("Failed to reach {download_url}"))?;
    if !resp.status().is_success() {
        bail!("Download {download_url} returned HTTP {}", resp.status());
    }

    let total = resp.content_length().unwrap_or(88_000_000);
    let mut bytes = Vec::with_capacity(total as usize);
    let mut downloaded: u64 = 0;
    while let Some(chunk) = resp.chunk().await.context("Download interrupted")? {
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        bytes.extend_from_slice(&chunk);
        let pct = (downloaded as f32 / total.max(1) as f32).clamp(0.0, 1.0);
        let mb_done = downloaded as f64 / (1024.0 * 1024.0);
        let mb_tot = total as f64 / (1024.0 * 1024.0);
        send_status(
            &format!("Downloading Velvet v{clean_ver} ({mb_done:.1} / {mb_tot:.1} MB)..."),
            0.14 + 0.68 * pct,
        );
    }

    send_status("Extracting files...", 0.85);
    let target_dir = install_dir();
    std::fs::create_dir_all(&target_dir)
        .with_context(|| format!("Failed to create {}", target_dir.display()))?;

    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).context("Invalid Velvet portable zip")?;
    let total_entries = archive.len().max(1);
    for idx in 0..archive.len() {
        let mut entry = archive.by_index(idx)?;
        let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = target_dir.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path)?;
        } else {
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut out_file = std::fs::File::create(&out_path)
                .with_context(|| format!("Failed to write {}", out_path.display()))?;
            std::io::copy(&mut entry, &mut out_file)?;
        }
        let ext_pct = (idx + 1) as f32 / total_entries as f32;
        send_status("Extracting files...", 0.85 + 0.10 * ext_pct);
    }

    send_status("Creating shortcuts...", 0.96);
    if let Ok(current_setup) = std::env::current_exe() {
        let stored_setup = target_dir.join("VelvetSetup.exe");
        if current_setup != stored_setup {
            let _ = std::fs::copy(&current_setup, &stored_setup);
        }
    }
    let exe_path = target_dir.join("Velvet.exe");
    let _ = create_windows_shortcuts_and_uninstall(&target_dir, &exe_path, &clean_ver);

    send_status("Launching Velvet...", 1.0);
    let _ = tx.send(SetupEvent::Done { exe_path });
    ctx.request_repaint();
    Ok(())
}

fn launch_installed_app(exe_path: &Path) -> Result<()> {
    std::process::Command::new(exe_path)
        .spawn()
        .with_context(|| format!("Failed to launch {}", exe_path.display()))?;
    Ok(())
}

fn create_windows_shortcuts_and_uninstall(
    install_dir: &Path,
    exe_path: &Path,
    version: &str,
) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let exe_s = exe_path.display().to_string().replace('\'', "''");
        let dir_s = install_dir.display().to_string().replace('\'', "''");
        let setup_s = install_dir
            .join("VelvetSetup.exe")
            .display()
            .to_string()
            .replace('\'', "''");
        let ver_s = version.replace('\'', "''");

        let ps = format!(
            "$ws = New-Object -ComObject WScript.Shell; \
             $sm = Join-Path ([Environment]::GetFolderPath('Programs')) 'Velvet.lnk'; \
             $dk = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Velvet.lnk'; \
             foreach ($p in @($sm, $dk)) {{ \
               $s = $ws.CreateShortcut($p); \
               $s.TargetPath = '{exe_s}'; \
               $s.WorkingDirectory = '{dir_s}'; \
               $s.IconLocation = '{exe_s},0'; \
               $s.Save(); \
             }}; \
             $reg = 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Velvet'; \
             New-Item -Path $reg -Force | Out-Null; \
             Set-ItemProperty -Path $reg -Name 'DisplayName' -Value 'Velvet'; \
             Set-ItemProperty -Path $reg -Name 'Publisher' -Value 'Vyrde'; \
             Set-ItemProperty -Path $reg -Name 'DisplayVersion' -Value '{ver_s}'; \
             Set-ItemProperty -Path $reg -Name 'DisplayIcon' -Value '{exe_s}'; \
             Set-ItemProperty -Path $reg -Name 'InstallLocation' -Value '{dir_s}'; \
             Set-ItemProperty -Path $reg -Name 'UninstallString' -Value '\"{setup_s}\" --uninstall'; \
             Set-ItemProperty -Path $reg -Name 'NoModify' -Value 1 -Type DWord; \
             Set-ItemProperty -Path $reg -Name 'NoRepair' -Value 1 -Type DWord"
        );
        let _ = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = (install_dir, exe_path, version);
    }
    Ok(())
}

fn run_uninstall(install_dir: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let dir_s = install_dir.display().to_string().replace('\'', "''");
        let ps = format!(
            "Stop-Process -Name 'Velvet' -Force -ErrorAction SilentlyContinue; \
             Remove-Item (Join-Path ([Environment]::GetFolderPath('Programs')) 'Velvet.lnk') -Force -ErrorAction SilentlyContinue; \
             Remove-Item (Join-Path ([Environment]::GetFolderPath('Desktop')) 'Velvet.lnk') -Force -ErrorAction SilentlyContinue; \
             Remove-Item 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Velvet' -Recurse -Force -ErrorAction SilentlyContinue; \
             Start-Sleep -Milliseconds 400; \
             Remove-Item '{dir_s}' -Recurse -Force -ErrorAction SilentlyContinue"
        );
        let _ = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = install_dir;
    }
    Ok(())
}
