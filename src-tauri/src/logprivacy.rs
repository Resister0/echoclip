//! What "Send log" leaves out besides email addresses: the home folder and the account name in paths. A sent log is
//! readable by anyone with its link, and full paths showed the person's account name (often their real name):
//! "/home/<name>/Videos", "C:\Users\<name>\AppData\...". The home folder becomes "~", the account name inside any
//! other path (a second drive mounted under /run/media/<name>/) becomes "[user]". 9 Dec 2026.
//! Since 23 Dec 2026 also the Discord user name (written into the log up to 2.0.62) and the account's id in Echo Cloud's folder: both say who
//! somebody is just as well. The admin page still shows whose log it is when they were signed in.

/// `s` with this PC's home folder and account name taken out of paths, and without the Discord name and the cloud account's id
pub fn hide_home(s: &str) -> String {
    let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
    let user = std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" }).unwrap_or_default();
    hide_cloud_id(&hide_discord(&hide_in(s, &home, &user)))
}

/// "discord: connected (user nova)" -> "discord: connected". To the end of the line: an old Discord name can hold a bracket.
fn hide_discord(s: &str) -> String {
    const LINE: &str = "discord: connected";
    s.split_inclusive('\n')
        .map(|l| match l.find("discord: connected (user") {
            Some(p) => format!("{}{}", &l[..p + LINE.len()], &l[l.trim_end_matches(['\r', '\n']).len()..]),
            None => l.to_string(),
        })
        .collect()
}

/// The id after "echo-cloud/u/" becomes "[id]": in the settings, in a web address (as it is or with %2F) and in rclone's
/// "S3 bucket echo-cloud path u/<id>". Asking for a list has the folder further back in the address, "echo-cloud?...&prefix=u%2F<id>%2F".
/// Any other folder called "u" stays.
fn hide_cloud_id(s: &str) -> String {
    const BUCKET: &str = "echo-cloud";
    let s = hide_after(s, &["echo-cloud/u/", "echo-cloud path u/", "echo-cloud%2Fu%2F", "echo-cloud%2fu%2f", "echo-cloud\\\\u\\\\", "echo-cloud\\u\\"]); // English for everybody
    let mut out = String::with_capacity(s.len());
    let mut rest = s.as_str();
    while let Some(p) = rest.find(BUCKET) {
        let after = p + BUCKET.len();
        out.push_str(&rest[..after]);
        rest = &rest[after..];
        if rest.starts_with('?') || rest.starts_with("/?") {
            let end = rest.find(|c: char| c.is_whitespace() || c == '"').unwrap_or(rest.len());
            out.push_str(&hide_after(&rest[..end], &["=u/", "=u%2F", "=u%2f"]));
            rest = &rest[end..];
        }
    }
    out.push_str(rest);
    out
}

/// every id that stands right after one of `marks` becomes "[id]"
fn hide_after(s: &str, marks: &[&str]) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(id) = marks.iter().filter_map(|m| rest.find(m).map(|p| p + m.len())).min() {
        out.push_str(&rest[..id]);
        rest = &rest[id..];
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')).unwrap_or(rest.len());
        if end > 0 {
            out.push_str("[id]");
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// the work of `hide_home`, with the home folder and the account name given (tests)
fn hide_in(s: &str, home: &str, user: &str) -> String {
    let mut out = s.to_string();
    let home = home.trim_end_matches(['/', '\\']);
    // a home folder of 2 parts or fewer ("/", "C:") would hide every path - leave it
    if home.split(['/', '\\']).filter(|p| !p.is_empty()).count() >= 2 {
        out = replace_path(&out, home, "~");
        // the same folder written with the other slash (Windows paths in a URL or from a tool)
        let other = if home.contains('\\') { home.replace('\\', "/") } else { home.replace('/', "\\") };
        out = replace_path(&out, &other, "~");
    }
    // the account name as a whole folder name anywhere else; a very short or very common one stays (it would hide
    // ordinary words in folder names)
    let common = ["user", "admin", "root", "home", "users", "public", "default", "media", "games", "steam"];
    if user.chars().count() >= 3 && !common.contains(&user.to_lowercase().as_str()) {
        for (a, b) in [("/", "/"), ("\\", "\\")] {
            out = replace_path(&out, &format!("{a}{user}{b}"), &format!("{a}[user]{b}"));
        }
    }
    out
}

/// every `from` (ASCII letters in any case: Windows paths ignore case) replaced by `to`
fn replace_path(s: &str, from: &str, to: &str) -> String {
    if from.is_empty() {
        return s.to_string();
    }
    let (ls, lf) = (s.to_ascii_lowercase(), from.to_ascii_lowercase());
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while let Some(p) = ls[i..].find(&lf) {
        out.push_str(&s[i..i + p]);
        out.push_str(to);
        i += p + lf.len();
    }
    out.push_str(&s[i..]);
    out
}

#[cfg(test)]
mod tests {
    use super::{hide_cloud_id, hide_discord, hide_home, hide_in};

    #[test]
    fn home_and_account_name_leave_the_log() {
        let l = "\"clips_dir\": \"/home/zombie/Videos\",\ngame icon: /home/zombie/.local/share/Steam/x.jpg\nsecond drive /run/media/zombie/Games/clip.mp4";
        let o = hide_in(l, "/home/zombie", "zombie");
        assert!(!o.contains("zombie"), "{o}");
        assert!(o.contains("\"~/Videos\"") && o.contains("~/.local/share/Steam") && o.contains("/run/media/[user]/Games"));
        // Windows: any case, both slashes
        let w = "C:\\Users\\Kim Ro\\Videos\\Echo and c:/users/kim ro/AppData/x and D:\\Kim Ro\\clips";
        let o = hide_in(w, "C:\\Users\\Kim Ro", "Kim Ro");
        assert_eq!(o, "~\\Videos\\Echo and ~/AppData/x and D:\\[user]\\clips");
    }

    #[test]
    fn ordinary_words_stay() {
        // a common or short account name isn't hidden inside other folder names, a bare "/" home hides nothing
        assert_eq!(hide_in("/run/media/user/Games/a", "/home/user", "user"), "/run/media/user/Games/a");
        assert_eq!(hide_in("D:\\ab\\x", "C:\\Users\\ab", "ab"), "D:\\ab\\x");
        assert_eq!(hide_in("/usr/lib/x and /home/kim/y", "/", "kim"), "/usr/lib/x and /home/[user]/y");
        assert_eq!(hide_in("nothing here", "", ""), "nothing here");
    }

    #[test]
    fn the_discord_name_leaves_the_log() {
        let l = "[17:08:31] discord: connected (user nova.k)\r\n[17:08:32] discord: status cleared\n[17:09:02] discord: connected (user a) b (c)\n";
        assert_eq!(hide_discord(l), "[17:08:31] discord: connected\r\n[17:08:32] discord: status cleared\n[17:09:02] discord: connected\n");
        // the last line without an end, and today's own line
        assert_eq!(hide_discord("discord: connected (user nova"), "discord: connected");
        assert_eq!(hide_discord("discord: connected\nsave: ok"), "discord: connected\nsave: ok");
    }

    #[test]
    fn the_cloud_accounts_id_leaves_the_log() {
        for (a, b) in [
            (r#""root": "echo-cloud/u/4f9c-12ab","#, r#""root": "echo-cloud/u/[id]","#),
            ("https://x.example/echo-cloud/u/4f9c/Echo/a.mp4?x=1", "https://x.example/echo-cloud/u/[id]/Echo/a.mp4?x=1"),
            ("https://x.example/echo-cloud%2Fu%2F4f9c%2FEcho", "https://x.example/echo-cloud%2Fu%2F[id]%2FEcho"),
            ("S3 bucket echo-cloud path u/4f9c: no such file", "S3 bucket echo-cloud path u/[id]: no such file"),
            ("echo-cloud\\u\\4f9c\\Echo and echo-cloud/u/77 twice", "echo-cloud\\u\\[id]\\Echo and echo-cloud/u/[id] twice"),
            ("ends with echo-cloud/u/4f9c", "ends with echo-cloud/u/[id]"),
            // rclone 1.75 without a connection: a list, and the next page of one
            (r#"Get "http://127.0.0.1:1/echo-cloud?delimiter=%2F&encoding-type=url&list-type=2&max-keys=1000&prefix=u%2F4f9c-12ab%2FEcho%2F": dial tcp 127.0.0.1:1: connect: connection refused"#,
                r#"Get "http://127.0.0.1:1/echo-cloud?delimiter=%2F&encoding-type=url&list-type=2&max-keys=1000&prefix=u%2F[id]%2FEcho%2F": dial tcp 127.0.0.1:1: connect: connection refused"#),
            ("echo-cloud/?marker=u%2F4f9c%2Fa.mp4&prefix=u/4f9c/ and echo-cloud/u/4f9c", "echo-cloud/?marker=u%2F[id]%2Fa.mp4&prefix=u/[id]/ and echo-cloud/u/[id]"),
        ] {
            assert_eq!(hide_cloud_id(a), b);
        }
        for stays in ["/home/x/u/clips", "D:\\u\\4f9c", "https://echoclip.link/u/nova", "echo-cloud: new storage keys", "echo-cloud/u/", "echo-cloud", "echo-cloud?prefix=Echo%2F", "https://x.example/other?prefix=u%2F4f9c%2F"] {
            assert_eq!(hide_cloud_id(stays), stays);
        }
    }

    #[test]
    fn one_call_takes_out_all_of_it() {
        let o = hide_home("discord: connected (user nova)\n\"root\": \"echo-cloud/u/4f9c\"");
        assert_eq!(o, "discord: connected\n\"root\": \"echo-cloud/u/[id]\"");
    }
}
