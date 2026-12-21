// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Debian package names, file names, control data and dependency fields.

use std::collections::BTreeMap;

/// Policy 5.6.1: lowercase letters, digits, `+ - .`, at least two
/// characters, starting with a letter or digit.
pub fn valid_name(s: &str) -> bool {
    s.len() >= 2
        && s.len() <= 100
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"+-.".contains(&c))
}

fn valid_version(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s.as_bytes()[0].is_ascii_digit()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".+-~:".contains(&c))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebFile {
    pub package: String,
    pub version: String,
    pub arch: String,
}

/// `name_version_arch.deb`, with an epoch written as `%3a` as dpkg-name does.
pub fn parse_filename(file: &str) -> Option<DebFile> {
    let stem = file.strip_suffix(".deb")?;
    let mut it = stem.split('_');
    let (p, v, a) = (it.next()?, it.next()?, it.next()?);
    if it.next().is_some() {
        return None;
    }
    let version = v.replace("%3a", ":").replace("%3A", ":");
    if !valid_name(p)
        || !valid_version(&version)
        || a.is_empty()
        || !a
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    {
        return None;
    }
    Some(DebFile {
        package: p.to_string(),
        version,
        arch: a.to_string(),
    })
}

/// RFC 822 style control data as printed by `dpkg-deb -f`.
pub fn parse_control(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let mut last: Option<String> = None;
    for line in text.lines() {
        if line.starts_with(' ') || line.starts_with('\t') {
            if let Some(k) = &last
                && let Some(v) = map.get_mut(k)
            {
                let v: &mut String = v;
                v.push('\n');
                v.push_str(line.trim());
            }
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            let k = k.trim().to_string();
            map.insert(k.clone(), v.trim().to_string());
            last = Some(k);
        }
    }
    map
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rel {
    pub name: String,
    pub op: Option<String>,
    pub version: Option<String>,
}

impl Rel {
    pub fn accepts(&self, have: &str) -> bool {
        match (&self.op, &self.version) {
            (Some(op), Some(v)) => crate::version::satisfies(have, op, v),
            _ => true,
        }
    }
}

fn parse_rel(s: &str) -> Option<Rel> {
    let s = s.trim();
    let end = s
        .find(|c: char| c.is_whitespace() || "([<:".contains(c))
        .unwrap_or(s.len());
    let name = &s[..end];
    if name.is_empty() {
        return None;
    }
    let (mut op, mut version) = (None, None);
    if let Some(open) = s.find('(')
        && let Some(close) = s[open..].find(')')
    {
        let inner = s[open + 1..open + close].trim();
        let split = inner
            .find(|c: char| !"<>=".contains(c))
            .unwrap_or(inner.len());
        let (o, v) = inner.split_at(split);
        if !o.is_empty() && !v.trim().is_empty() {
            op = Some(o.to_string());
            version = Some(v.trim().to_string());
        }
    }
    Some(Rel {
        name: name.to_string(),
        op,
        version,
    })
}

/// A Depends field: groups joined by `,`, alternatives inside by `|`.
pub fn parse_depends(field: &str) -> Vec<Vec<Rel>> {
    field
        .split(',')
        .map(|g| g.split('|').filter_map(parse_rel).collect::<Vec<_>>())
        .filter(|g| !g.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filenames() {
        assert_eq!(
            parse_filename("orbit-files_1.1.5_amd64.deb"),
            Some(DebFile {
                package: "orbit-files".into(),
                version: "1.1.5".into(),
                arch: "amd64".into()
            })
        );
        assert_eq!(
            parse_filename("sputnik-grub_1.1.1_all.deb").unwrap().arch,
            "all"
        );
        assert_eq!(
            parse_filename("foo_1%3a2.0-1_arm64.deb").unwrap().version,
            "1:2.0-1"
        );
        assert_eq!(parse_filename("Orbit-1.1.5-debian13-amd64.tar.gz"), None);
        assert_eq!(parse_filename("bad name_1.0_all.deb"), None);
        assert_eq!(parse_filename("x_1.0_amd64.deb"), None);
        assert_eq!(parse_filename("a_b_c_d.deb"), None);
        assert_eq!(parse_filename("pkg_v1.0_all.deb"), None);
    }

    #[test]
    fn depends() {
        let d = parse_depends(
            "orbit-settings (>= 1.1.4), libc6 (>= 2.41), busybox-static | busybox, python3:any, foo [amd64] <!nocheck>",
        );
        assert_eq!(d.len(), 5);
        assert_eq!(d[0][0].name, "orbit-settings");
        assert_eq!(d[0][0].op.as_deref(), Some(">="));
        assert_eq!(d[0][0].version.as_deref(), Some("1.1.4"));
        assert!(d[0][0].accepts("1.1.5"));
        assert!(!d[0][0].accepts("1.1.3"));
        assert_eq!(d[2].len(), 2);
        assert_eq!(d[3][0].name, "python3");
        assert_eq!(d[4][0].name, "foo");
        let d = parse_depends("sanctuary (= 1.3.0)");
        assert!(d[0][0].accepts("1.3.0") && !d[0][0].accepts("1.3.1"));
    }

    #[test]
    fn control() {
        let c = parse_control(
            "Package: zenit\nVersion: 1.3.1\nDescription: Hardware\n more text\n .\n end\n",
        );
        assert_eq!(c["Package"], "zenit");
        assert_eq!(c["Description"], "Hardware\nmore text\n.\nend");
    }
}
