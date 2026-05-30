use std::fs;
use zed_extension_api::{
    self as zed,
    settings::LspSettings,
    Architecture, LanguageServerInstallationStatus, Os, Result,
};

// Binaries are downloaded from the `bundt` core repo's GitHub releases.
// Each release must include platform assets named bundt-{arch}-{os}[.exe].
const BUNDT_GITHUB_REPO: &str = "sleb/bundt";
const SERVER_NAME: &str = "bundt";

struct BundtExtension {
    cached_binary_path: Option<String>,
}

impl BundtExtension {
    fn resolve_binary(
        &mut self,
        language_server_id: &zed::LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<String> {
        // 1. Explicit user override: `lsp.bundt.binary.path` in settings.json.
        //    This takes priority over everything — useful for local builds or pinned versions.
        if let Ok(settings) = LspSettings::for_worktree(SERVER_NAME, worktree) {
            if let Some(binary) = settings.binary {
                if let Some(path) = binary.path {
                    return Ok(path);
                }
            }
        }

        // 2. System PATH — picks up a user-installed bundt without a settings change.
        if let Some(path) = worktree.which(SERVER_NAME) {
            return Ok(path);
        }

        // 3. Previously downloaded binary still on disk.
        if let Some(path) = &self.cached_binary_path {
            if fs::metadata(path).map_or(false, |m| m.is_file()) {
                return Ok(path.clone());
            }
        }

        // 4. Download the latest release from GitHub.
        self.download_binary(language_server_id)
    }

    fn download_binary(
        &mut self,
        language_server_id: &zed::LanguageServerId,
    ) -> Result<String> {
        zed::set_language_server_installation_status(
            language_server_id,
            &LanguageServerInstallationStatus::CheckingForUpdate,
        );

        let release = zed::latest_github_release(
            BUNDT_GITHUB_REPO,
            zed::GithubReleaseOptions {
                require_assets: true,
                pre_release: false,
            },
        )?;

        let (os, arch) = zed::current_platform();
        let asset_name = asset_name_for_platform(os, arch)?;

        let asset = release
            .assets
            .iter()
            .find(|a| a.name == asset_name)
            .ok_or_else(|| format!("no release asset found for {asset_name}"))?;

        let version_dir = format!("bundt-{}", release.version);
        let binary_name = match os {
            Os::Windows => "bundt.exe",
            _ => "bundt",
        };
        let binary_path = format!("{version_dir}/{binary_name}");

        if !fs::metadata(&binary_path).map_or(false, |m| m.is_file()) {
            zed::set_language_server_installation_status(
                language_server_id,
                &LanguageServerInstallationStatus::Downloading,
            );

            zed::download_file(&asset.download_url, &binary_path, zed::DownloadedFileType::Uncompressed)
                .map_err(|e| format!("failed to download bundt {}: {e}", release.version))?;

            zed::make_file_executable(&binary_path)
                .map_err(|e| format!("failed to make bundt executable: {e}"))?;

            // Remove stale version directories so disk usage doesn't grow unboundedly.
            if let Ok(entries) = fs::read_dir(".") {
                for entry in entries.flatten() {
                    let name = entry.file_name();
                    let name = name.to_string_lossy();
                    if name.starts_with("bundt-") && name != version_dir {
                        fs::remove_dir_all(entry.path()).ok();
                    }
                }
            }
        }

        self.cached_binary_path = Some(binary_path.clone());
        Ok(binary_path)
    }
}

impl zed::Extension for BundtExtension {
    fn new() -> Self {
        Self {
            cached_binary_path: None,
        }
    }

    fn language_server_command(
        &mut self,
        language_server_id: &zed::LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<zed::Command> {
        let command = self.resolve_binary(language_server_id, worktree)?;

        // Allow the user to pass extra args to bundt (e.g. a custom downstream LSP path)
        // via `lsp.bundt.binary.arguments` in settings.json.
        let args = LspSettings::for_worktree(SERVER_NAME, worktree)
            .ok()
            .and_then(|s| s.binary)
            .and_then(|b| b.arguments)
            .unwrap_or_default();

        Ok(zed::Command {
            command,
            args,
            env: Default::default(),
        })
    }
}

fn asset_name_for_platform(os: Os, arch: Architecture) -> Result<String> {
    let arch_str = match arch {
        Architecture::Aarch64 => "aarch64",
        Architecture::X8664 => "x86_64",
        Architecture::X86 => return Err("bundt does not ship x86 binaries".into()),
    };
    let os_str = match os {
        Os::Mac => "apple-darwin",
        Os::Linux => "unknown-linux-gnu",
        Os::Windows => "pc-windows-msvc",
    };
    let stem = format!("bundt-{arch_str}-{os_str}");
    Ok(match os {
        Os::Windows => format!("{stem}.exe"),
        _ => stem,
    })
}

zed::register_extension!(BundtExtension);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_names_match_bundt_release_convention() {
        assert_eq!(
            asset_name_for_platform(Os::Mac, Architecture::Aarch64).unwrap(),
            "bundt-aarch64-apple-darwin"
        );
        assert_eq!(
            asset_name_for_platform(Os::Mac, Architecture::X8664).unwrap(),
            "bundt-x86_64-apple-darwin"
        );
        assert_eq!(
            asset_name_for_platform(Os::Linux, Architecture::X8664).unwrap(),
            "bundt-x86_64-unknown-linux-gnu"
        );
        assert_eq!(
            asset_name_for_platform(Os::Windows, Architecture::X8664).unwrap(),
            "bundt-x86_64-pc-windows-msvc.exe"
        );
        assert!(asset_name_for_platform(Os::Linux, Architecture::X86).is_err());
    }
}
