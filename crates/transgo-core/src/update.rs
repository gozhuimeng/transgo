//! 更新检查：解析静态 JSON 清单、比较版本并选出当前包类型对应的下载项。

use std::cmp::Ordering;
use std::time::Duration;

use indexmap::IndexMap;
use semver::Version;
use serde::Deserialize;

use crate::error::{Error, Result};
use crate::transport::{HttpRequest, HttpTransport};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageType {
    Installer,
    Portable,
    LinuxBinary,
}

impl PackageType {
    pub fn asset_key(self) -> &'static str {
        match self {
            PackageType::Installer => "installer",
            PackageType::Portable => "portable",
            PackageType::LinuxBinary => "binary",
        }
    }
}

/// 当前编译目标对应的清单平台键（首版只覆盖 x86_64 Windows/Linux）。
pub fn current_platform_key() -> &'static str {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        "windows-x64"
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        "linux-x64"
    } else {
        "unknown"
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct UpdateAsset {
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct PlatformAssets {
    pub installer: Option<UpdateAsset>,
    pub portable: Option<UpdateAsset>,
    pub binary: Option<UpdateAsset>,
}

impl PlatformAssets {
    pub fn for_package(&self, package_type: PackageType) -> Option<&UpdateAsset> {
        match package_type {
            PackageType::Installer => self.installer.as_ref(),
            PackageType::Portable => self.portable.as_ref(),
            PackageType::LinuxBinary => self.binary.as_ref(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct UpdateManifest {
    pub version: String,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub notes_url: Option<String>,
    #[serde(default)]
    pub platforms: IndexMap<String, PlatformAssets>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateAvailable {
    pub current_version: String,
    pub latest_version: String,
    pub notes_url: Option<String>,
    pub package_type: PackageType,
    pub asset: UpdateAsset,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateOutcome {
    UpToDate {
        current_version: String,
        latest_version: String,
    },
    Available(UpdateAvailable),
}

/// 解析更新清单 JSON。
pub fn parse_manifest(raw: &str) -> Result<UpdateManifest> {
    serde_json::from_str(raw).map_err(|err| {
        Error::remote(
            format!("更新清单格式错误：{err}"),
            format!("Invalid update manifest format: {err}"),
        )
    })
}

/// 按语义化版本比较；允许前导 `v`。
pub fn compare_versions(current: &str, latest: &str) -> Result<Ordering> {
    let current_v = parse_version(current)?;
    let latest_v = parse_version(latest)?;
    Ok(latest_v.cmp(&current_v))
}

fn parse_version(raw: &str) -> Result<Version> {
    let trimmed = raw.trim();
    let cleaned = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    Version::parse(cleaned).map_err(|err| {
        Error::remote(
            format!("版本号格式非法：{raw:?}（{err}）"),
            format!("Invalid version format: {raw:?} ({err})"),
        )
    })
}

/// 根据清单判断是否有更新，并选出平台与包类型对应的下载项。
pub fn resolve_update(
    manifest: &UpdateManifest,
    current_version: &str,
    platform_key: &str,
    package_type: PackageType,
) -> Result<UpdateOutcome> {
    let latest_version = parse_version(&manifest.version)?;
    let current = parse_version(current_version)?;
    if latest_version <= current {
        return Ok(UpdateOutcome::UpToDate {
            current_version: current.to_string(),
            latest_version: latest_version.to_string(),
        });
    }
    let assets = manifest.platforms.get(platform_key).ok_or_else(|| {
        Error::remote(
            format!("更新清单缺少当前平台：{platform_key}"),
            format!("Update manifest is missing the current platform: {platform_key}"),
        )
    })?;
    let asset = assets.for_package(package_type).cloned().ok_or_else(|| {
        Error::remote(
            format!(
                "更新清单缺少当前包类型（{}）的下载项",
                package_type.asset_key()
            ),
            format!(
                "Update manifest is missing a download for the current package type ({})",
                package_type.asset_key()
            ),
        )
    })?;
    if !(asset.url.starts_with("http://") || asset.url.starts_with("https://")) {
        return Err(Error::remote(
            format!("更新清单下载地址非法：{}", asset.url),
            format!("Invalid download URL in update manifest: {}", asset.url),
        ));
    }
    if asset.sha256.trim().is_empty() {
        return Err(Error::remote(
            "更新清单缺少 SHA-256",
            "Update manifest is missing SHA-256",
        ));
    }
    Ok(UpdateOutcome::Available(UpdateAvailable {
        current_version: current.to_string(),
        latest_version: latest_version.to_string(),
        notes_url: manifest.notes_url.clone(),
        package_type,
        asset,
    }))
}

/// 拉取清单并检查更新（手动触发；不会下载或安装）。
pub fn check_for_update(
    manifest_url: &str,
    current_version: &str,
    platform_key: &str,
    package_type: PackageType,
    transport: &dyn HttpTransport,
    timeout: Duration,
) -> Result<UpdateOutcome> {
    let request = HttpRequest::get(manifest_url);
    let response = transport.send(&request, timeout)?;
    if !(200..=299).contains(&response.status) {
        return Err(Error::remote(
            format!("检查更新失败：HTTP {}", response.status),
            format!("Update check failed: HTTP {}", response.status),
        ));
    }
    let manifest = parse_manifest(&response.body)?;
    resolve_update(&manifest, current_version, platform_key, package_type)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Result as TransportResult;
    use crate::transport::HttpResponse;

    const SAMPLE: &str = r#"{
      "version": "0.2.0",
      "published_at": "2026-12-20T00:00:00Z",
      "notes_url": "https://example.com/releases/v0.2.0",
      "platforms": {
        "windows-x64": {
          "installer": { "url": "https://example.com/setup.msi", "size": 100, "sha256": "aaa" },
          "portable":  { "url": "https://example.com/portable.zip", "size": 80, "sha256": "bbb" }
        },
        "linux-x64": {
          "binary": { "url": "https://example.com/transgo", "size": 70, "sha256": "ccc" }
        }
      }
    }"#;

    struct MockTransport {
        status: u16,
        body: String,
        captured: std::sync::Mutex<Vec<HttpRequest>>,
    }

    impl MockTransport {
        fn new(status: u16, body: &str) -> Self {
            Self {
                status,
                body: body.to_string(),
                captured: std::sync::Mutex::new(Vec::new()),
            }
        }
    }

    impl HttpTransport for MockTransport {
        fn send(&self, request: &HttpRequest, _timeout: Duration) -> TransportResult<HttpResponse> {
            self.captured.lock().unwrap().push(request.clone());
            Ok(HttpResponse {
                status: self.status,
                body: self.body.clone(),
            })
        }
    }

    #[test]
    fn version_compare_cases() {
        assert_eq!(
            compare_versions("0.1.0", "0.2.0").unwrap(),
            Ordering::Greater
        );
        assert_eq!(
            compare_versions("v0.2.0", "0.2.0").unwrap(),
            Ordering::Equal
        );
        assert_eq!(
            compare_versions("0.2.0", "0.2.0-rc.1").unwrap(),
            Ordering::Less
        );
        assert!(compare_versions("bad", "0.2.0").is_err());
    }

    #[test]
    fn resolve_update_by_package_type() {
        let manifest = parse_manifest(SAMPLE).unwrap();
        let portable =
            resolve_update(&manifest, "0.1.0", "windows-x64", PackageType::Portable).unwrap();
        match portable {
            UpdateOutcome::Available(info) => {
                assert_eq!(info.latest_version, "0.2.0");
                assert_eq!(info.asset.url, "https://example.com/portable.zip");
                assert_eq!(info.asset.size, 80);
                assert_eq!(
                    info.notes_url.as_deref(),
                    Some("https://example.com/releases/v0.2.0")
                );
            }
            other => panic!("expected available, got {other:?}"),
        }

        let installer =
            resolve_update(&manifest, "0.1.0", "windows-x64", PackageType::Installer).unwrap();
        assert!(matches!(installer, UpdateOutcome::Available(info) if info.asset.sha256 == "aaa"));

        let linux =
            resolve_update(&manifest, "0.1.0", "linux-x64", PackageType::LinuxBinary).unwrap();
        assert!(
            matches!(linux, UpdateOutcome::Available(info) if info.asset.url.ends_with("/transgo"))
        );

        // 已是新版：UpToDate
        let up = resolve_update(&manifest, "v0.2.0", "windows-x64", PackageType::Portable).unwrap();
        assert!(matches!(up, UpdateOutcome::UpToDate { .. }));
        let older =
            resolve_update(&manifest, "0.3.0", "windows-x64", PackageType::Portable).unwrap();
        assert!(matches!(older, UpdateOutcome::UpToDate { .. }));

        // 缺少平台/包类型
        assert!(resolve_update(&manifest, "0.1.0", "macos-arm64", PackageType::Portable).is_err());
        assert!(resolve_update(&manifest, "0.1.0", "linux-x64", PackageType::Installer).is_err());
    }

    #[test]
    fn reject_bad_manifest_assets() {
        assert!(parse_manifest("not json").is_err());
        let bad_url = SAMPLE.replace("https://example.com/portable.zip", "file:///tmp/x");
        let manifest = parse_manifest(&bad_url).unwrap();
        assert!(resolve_update(&manifest, "0.1.0", "windows-x64", PackageType::Portable).is_err());
        let empty_sha = SAMPLE.replace("\"bbb\"", "\"\"");
        let manifest = parse_manifest(&empty_sha).unwrap();
        assert!(resolve_update(&manifest, "0.1.0", "windows-x64", PackageType::Portable).is_err());
    }

    #[test]
    fn check_for_update_uses_transport() {
        let transport = MockTransport::new(200, SAMPLE);
        let outcome = check_for_update(
            "https://example.com/update.json",
            "0.1.0",
            "windows-x64",
            PackageType::Installer,
            &transport,
            Duration::from_secs(5),
        )
        .unwrap();
        assert!(matches!(outcome, UpdateOutcome::Available(info) if info.asset.sha256 == "aaa"));
        let sent = transport.captured.lock().unwrap();
        assert_eq!(sent[0].method, "GET");
        assert_eq!(sent[0].url, "https://example.com/update.json");
        drop(sent);

        let fail = MockTransport::new(500, "oops");
        assert!(check_for_update(
            "https://example.com/update.json",
            "0.1.0",
            "windows-x64",
            PackageType::Portable,
            &fail,
            Duration::from_secs(5),
        )
        .is_err());

        let invalid = MockTransport::new(200, "{bad json");
        assert!(check_for_update(
            "https://example.com/update.json",
            "0.1.0",
            "windows-x64",
            PackageType::Portable,
            &invalid,
            Duration::from_secs(5),
        )
        .is_err());
    }
}
