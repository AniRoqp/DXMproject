// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Whether the Roblox on this PC is the one Roblox currently hands out.

use std::path::Path;

use serde_json::Value;

use super::http::Call;
use super::text::filled;
use crate::types::Outcome;

/// A version of Roblox.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RobloxBuild {
    /// As people know it, like `0.650.1`.
    pub version: String,
    /// As its folder is called, like `version-aa`.
    pub folder: String,
}

/// What Roblox hands out now, if the folder `here` holds another one. Nothing is said about which
/// of the two is older.
pub fn other_build(v: &Value, here: &str) -> Option<RobloxBuild> {
    let here = Some(here.trim()).filter(|folder| !folder.is_empty())?;
    let folder = filled(&v["clientVersionUpload"])?;
    let version = filled(&v["version"]).unwrap_or_else(|| folder.clone());
    (!folder.eq_ignore_ascii_case(here)).then_some(RobloxBuild { version, folder })
}

/// Compares the installed player with Roblox's newest one.
pub fn newer_roblox(player: Option<&Path>) -> Outcome<Option<RobloxBuild>> {
    // A player in a folder that isn't named after a build says nothing about its version.
    let Some(folder) = player.and_then(build_folder) else { return Ok(None) };
    let v = Call::get("clientsettings", "v2/client-version/WindowsPlayer").json()?;
    Ok(other_build(&v, folder))
}

fn build_folder(player: &Path) -> Option<&str> {
    let folder = player.parent()?.file_name()?.to_str()?;
    folder.to_ascii_lowercase().starts_with("version-").then_some(folder)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::http::fake;
    use super::*;

    #[test]
    fn another_build_is_an_update() {
        let check = |version: &str, build: Value, here| other_build(&json!({ "version": version, "clientVersionUpload": build }), here);
        let found = |version: &str| Some(RobloxBuild { version: version.to_owned(), folder: "version-aa".to_owned() });
        assert_eq!(check("0.650.1", json!("version-aa"), "version-bb"), found("0.650.1"));
        assert_eq!(check("0.650.1", json!("version-aa"), " VERSION-AA "), None);
        assert_eq!(check("", json!("version-aa"), "version-bb"), found("version-aa"));
        assert_eq!(check("0.650.1", Value::Null, "version-bb"), None);
        assert_eq!(check("0.650.1", json!("version-aa"), ""), None);
        assert_eq!(check("0.650.1", json!("version-aa"), "  "), None);
    }

    #[test]
    fn only_a_folder_named_after_a_build_is_compared() {
        let player = |folder: &str| Path::new("C:/Roblox").join(folder).join("RobloxPlayerBeta.exe");
        // Nothing answers yet, so these two can't have asked.
        assert_eq!(newer_roblox(None), Ok(None));
        assert_eq!(newer_roblox(Some(&player("Player"))), Ok(None));
        assert!(newer_roblox(Some(&player("version-bb"))).is_err());

        let _a = fake::answers(|a| {
            (a.url == "https://clientsettings.roblox.com/v2/client-version/WindowsPlayer")
                .then(|| fake::ok(json!({ "version": "0.650.1", "clientVersionUpload": "version-aa" })).unwrap())
        });
        assert_eq!(newer_roblox(Some(&player("version-aa"))), Ok(None));
        assert_eq!(newer_roblox(Some(&player("version-bb"))).unwrap().unwrap().version, "0.650.1");
    }
}
