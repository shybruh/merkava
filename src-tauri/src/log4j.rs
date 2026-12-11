//! Log4Shell (CVE-2021-44228) protection for servers. Minecraft 1.7 to 1.18.0 use a log4j that runs
//! `${jndi:…}` lookups found in logged text, so a player typing one in chat could make the server
//! load and run code from the internet. Clients are covered by the patched log config in Mojang's
//! version files (minecraft.rs); servers aren't, so this applies Mojang's published fix
//! (https://www.minecraft.net/en-us/article/important-message--security-vulnerability-java-edition):
//! - 1.7–1.11.2: Mojang's log4j2_17-111.xml, which drops every log line containing `${…}`
//! - 1.12–1.16.5: Mojang's log4j2_112-116.xml, which logs messages without lookups
//! - 1.17–1.18.0: `-Dlog4j2.formatMsgNoLookups=true`
//!
//! Both files are Mojang's, byte for byte (sha1 4bb89a97… and 02937d12…, matching their download
//! URLs), built in so the fix works offline.

use std::path::Path;

const CONFIG_17_111: &str = include_str!("log4j/log4j2_17-111.xml");
const CONFIG_112_116: &str = include_str!("log4j/log4j2_112-116.xml");

/// Which fix a server version needs
fn config_for(mc: &str) -> Option<(&'static str, &'static str)> {
    let v = crate::share::version_core(mc)?;
    match (v.first(), v.get(1)) {
        (Some(1), Some(7..=11)) => Some(("log4j2_17-111.xml", CONFIG_17_111)),
        (Some(1), Some(12..=16)) => Some(("log4j2_112-116.xml", CONFIG_112_116)),
        _ => None,
    }
}

/// JVM arguments that close Log4Shell on a server of Minecraft `mc`. The config file, when one is
/// needed, is written to `data_dir/log4j/`. Harmless on versions that were never affected.
pub fn server_jvm_args(mc: &str, data_dir: &Path) -> Result<Vec<String>, String> {
    // Read by log4j 2.10+ (1.12 and newer); older versions ignore it
    let mut args = vec!["-Dlog4j2.formatMsgNoLookups=true".to_string()];
    if let Some((name, text)) = config_for(mc) {
        let dir = data_dir.join("log4j");
        let path = dir.join(name);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(text) {
            std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't save the log4j fix: {e}"))?;
            std::fs::write(&path, text).map_err(|e| format!("Couldn't save the log4j fix: {e}"))?;
        }
        args.push(format!("-Dlog4j.configurationFile={}", path.display()));
    }
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_mojangs_fix_for_each_version() {
        assert_eq!(config_for("1.7.10").map(|c| c.0), Some("log4j2_17-111.xml"));
        assert_eq!(config_for("1.11.2").map(|c| c.0), Some("log4j2_17-111.xml"));
        assert_eq!(config_for("1.12").map(|c| c.0), Some("log4j2_112-116.xml"));
        assert_eq!(config_for("1.16.5").map(|c| c.0), Some("log4j2_112-116.xml"));
        assert_eq!(config_for("1.17.1"), None);
        assert_eq!(config_for("1.21.1"), None);
        assert_eq!(config_for("1.6.4"), None);
        assert_eq!(config_for("21w37a"), None);
        // The 1.7–1.11 file drops lines with lookups; the 1.12–1.16 one turns lookups off
        assert!(CONFIG_17_111.contains(r#"<RegexFilter regex="(?s).*\$\{[^}]*\}.*" onMatch="DENY""#));
        assert_eq!(CONFIG_112_116.matches("%msg{nolookups}").count(), 3);
    }

    #[test]
    fn writes_the_config_and_points_log4j_at_it() {
        let dir = std::env::temp_dir().join("merkava-log4j-test");
        let _ = std::fs::remove_dir_all(&dir);
        let args = server_jvm_args("1.12.2", &dir).unwrap();
        assert_eq!(args[0], "-Dlog4j2.formatMsgNoLookups=true");
        let path = args[1].strip_prefix("-Dlog4j.configurationFile=").unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), CONFIG_112_116);
        assert_eq!(server_jvm_args("1.18.2", &dir).unwrap(), vec!["-Dlog4j2.formatMsgNoLookups=true"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
