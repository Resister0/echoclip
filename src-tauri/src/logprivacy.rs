//! What "Send log" leaves out besides email addresses: the home folder and the account name in paths. A sent log is
//! readable by anyone with its link, and full paths showed the person's account name (often their real name):
//! "/home/<name>/Videos", "C:\Users\<name>\AppData\...". The home folder becomes "~", the account name inside any
//! other path (a second drive mounted under /run/media/<name>/) becomes "[user]". 9 Dec 2026.

/// `s` with this PC's home folder and account name taken out of paths
pub fn hide_home(s: &str) -> String {
    let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
    let user = std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" }).unwrap_or_default();
    hide_in(s, &home, &user)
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
    use super::hide_in;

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
}
