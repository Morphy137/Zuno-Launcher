//! Path portability for export/import: absolute paths are contracted to `%VAR%\rest` using the
//! exporting PC's environment and expanded again with the importing PC's environment.

/// Variables tried when contracting, most specific first so `%LOCALAPPDATA%` wins over
/// `%USERPROFILE%` for a path below both.
const PORTABLE_VARS: [&str; 9] = [
    "LOCALAPPDATA",
    "APPDATA",
    "USERPROFILE",
    "ProgramFiles(x86)",
    "ProgramFiles",
    "ProgramData",
    "OneDrive",
    "SystemRoot",
    "PUBLIC",
];

/// Snapshot of the environment variables used for path rewriting.
#[derive(Clone, Debug, Default)]
pub struct PathEnv {
    vars: Vec<(String, String)>,
}

impl PathEnv {
    /// The current process environment.
    pub fn from_system() -> Self {
        Self::from_pairs(PORTABLE_VARS.iter().filter_map(|&k| std::env::var(k).ok().map(|v| (k.to_string(), v))))
    }

    /// Explicit variables (tests, or a foreign PC's environment).
    pub fn from_pairs(pairs: impl IntoIterator<Item = (String, String)>) -> Self {
        let mut vars: Vec<(String, String)> = pairs
            .into_iter()
            .map(|(k, v)| (k, v.trim_end_matches(['\\', '/']).to_string()))
            .filter(|(_, v)| !v.is_empty())
            .collect();
        // Longest value first: the deepest matching folder gives the most portable result.
        vars.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
        Self { vars }
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.vars.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    /// `C:\Users\me\AppData\Local\X\x.exe` → `%LOCALAPPDATA%\X\x.exe`. Paths outside every known
    /// folder, and anything that is not an absolute path, are returned unchanged.
    pub fn contract(&self, path: &str) -> String {
        for (name, value) in &self.vars {
            if let Some(rest) = strip_prefix_ignore_case(path, value)
                && (rest.is_empty() || rest.starts_with(['\\', '/']))
            {
                return format!("%{name}%{rest}");
            }
        }
        path.to_string()
    }

    /// Expands `%VAR%` references. Unknown variables are kept literally so nothing is lost.
    pub fn expand(&self, path: &str) -> String {
        let mut out = String::with_capacity(path.len());
        let mut rest = path;
        while let Some(start) = rest.find('%') {
            out.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            match after.find('%') {
                Some(end) => {
                    let name = &after[..end];
                    match self.get(name) {
                        Some(value) if !name.is_empty() => out.push_str(value),
                        _ => {
                            out.push('%');
                            out.push_str(name);
                            out.push('%');
                        }
                    }
                    rest = &after[end + 1..];
                }
                None => {
                    out.push_str(&rest[start..]);
                    rest = "";
                }
            }
        }
        out.push_str(rest);
        out
    }
}

fn strip_prefix_ignore_case<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| &s[prefix.len()..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(user: &str) -> PathEnv {
        PathEnv::from_pairs([
            ("USERPROFILE".into(), format!(r"C:\Users\{user}")),
            ("LOCALAPPDATA".into(), format!(r"C:\Users\{user}\AppData\Local")),
            ("APPDATA".into(), format!(r"C:\Users\{user}\AppData\Roaming\")),
            ("ProgramFiles".into(), r"C:\Program Files".into()),
            ("ProgramFiles(x86)".into(), r"C:\Program Files (x86)".into()),
        ])
    }

    #[test]
    fn contracts_to_the_most_specific_variable() {
        let e = env("ana");
        assert_eq!(e.contract(r"C:\Users\ana\AppData\Local\Programs\x.exe"), r"%LOCALAPPDATA%\Programs\x.exe");
        assert_eq!(e.contract(r"c:\users\ANA\Documents\run.ps1"), r"%USERPROFILE%\Documents\run.ps1");
        assert_eq!(e.contract(r"C:\Program Files (x86)\App\a.exe"), r"%ProgramFiles(x86)%\App\a.exe");
        assert_eq!(e.contract(r"C:\Users\ana"), "%USERPROFILE%");
    }

    #[test]
    fn contract_respects_folder_boundaries_and_leaves_others_alone() {
        let e = env("ana");
        assert_eq!(e.contract(r"C:\Users\anabel\x.exe"), r"C:\Users\anabel\x.exe");
        assert_eq!(e.contract(r"D:\Tools\x.exe"), r"D:\Tools\x.exe");
        assert_eq!(
            e.contract("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"),
            "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
        );
    }

    #[test]
    fn expands_on_another_pc() {
        let other = env("bob");
        assert_eq!(other.expand(r"%LOCALAPPDATA%\Programs\x.exe"), r"C:\Users\bob\AppData\Local\Programs\x.exe");
        assert_eq!(other.expand(r"%appdata%\Zuno"), r"C:\Users\bob\AppData\Roaming\Zuno");
        assert_eq!(other.expand(r"%NOPE%\x and 100%"), r"%NOPE%\x and 100%");
        assert_eq!(other.expand("%%"), "%%");
    }

    #[test]
    fn contract_then_expand_round_trips_on_the_same_pc() {
        let e = env("ana");
        for p in [r"C:\Users\ana\AppData\Roaming\a\b.exe", r"C:\Program Files\App\a.exe", r"E:\x"] {
            assert_eq!(e.expand(&e.contract(p)), p);
        }
    }
}
