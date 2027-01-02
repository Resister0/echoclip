//! Settings, the pages about clips that are done: Storage, Sharing, Cloud. Which pages there are: `NAV` in settings_order.rs.
use super::order::{bx, bxb, dim, gone, Page};
use super::*;

impl Store {
    pub(super) fn storage_page(&self) -> Page {
        let share = |b: u64| if self.total > 0 { b as f64 / self.total as f64 } else { 0.0 };
        let mut acc = 0.0;
        let starts: Vec<String> = self
            .usage
            .iter()
            .map(|(_, b)| {
                let s = format!("{acc:.4}");
                acc += share(*b);
                s
            })
            .collect();
        let opts = self.usage.iter().map(|(n, b)| (format!("{:.4}", share(*b)), n.clone(), crate::library::fmt_size(*b))).collect();
        let usage = R { kind: "usage", keys: starts, opts, ..Default::default() };

        let folder = R {
            kind: "path",
            key: "clips_dir".into(),
            label: "Folder".into(),
            sub: "New clips are saved here. After a change Echo asks to restart, and the clips you already have stay in the old folder.".into(),
            value: self.s("clips_dir"),
            btn: "Open".into(),
            act: "openclips".into(),
            btn2: "Choose…".into(),
            act2: "pickclips".into(),
            ..Default::default()
        };
        let mut games = self.sw("game_folders", "A folder for each game", "Clips made outside a game stay in the main folder. \"Sort older clips\" moves clips with a game in their name into that game's folder, also from folders like \"Exported Clips\".");
        (games.btn, games.act) = ("Sort older clips".into(), "sortclips".into());
        let mut place = vec![folder, games, self.sw("name_by_game", "Name clips after the game", "\"Valorant 2026-10-31\" instead of \"Clip 2026-10-31\".")];
        // other apps' clip folders, read again each time (counts must follow clips deleted there)
        place.extend(crate::import::lines(std::path::Path::new(&self.s("clips_dir"))).into_iter().map(|(label, sub, btn, act)| self.button(&label, &sub, &btn, &act)));
        place.push(self.button("Import old clips", "From Medal, SteelSeries Moments, Outplayed, the NVIDIA App or any folder, with dates and game folders. Medal's titles, favourites, tags and bookmarks come along too. The other app keeps its files. Importing again only adds new clips.", "Choose folder…", "import"));

        let win = cfg!(windows);
        let mut cleanup = self.sel(
            "cleanup_days",
            "Delete old clips",
            if win { "Clips older than this go to the Recycle Bin." } else { "Clips older than this go to the Trash." },
            days_opts(&[(0, "Never"), (7, "After 7 days"), (14, "After 14 days"), (30, "After 30 days"), (60, "After 60 days"), (90, "After 90 days"), (180, "After 6 months")]),
        );
        (cleanup.btn, cleanup.act) = ("Clean up now".into(), "cleannow".into());
        let mut shrink = self.sel(
            "shrink_days",
            "Shrink old clips",
            "While the PC is idle and no game is running. The smaller file replaces the original and loses a little quality.",
            days_opts(&[(7, "After 7 days"), (14, "After 14 days"), (30, "After 30 days"), (60, "After 60 days"), (90, "After 90 days")]),
        );
        (shrink.key2, shrink.on2) = ("shrink_old".into(), self.b("shrink_old"));
        let limit = self.sel(
            "max_storage_gb",
            "Storage limit",
            if win { "When it's full, the oldest clips go to the Recycle Bin." } else { "When it's full, the oldest clips go to the Trash." },
            vec![opt("0", "Unlimited"), opt("25", "25 GB"), opt("50", "50 GB"), opt("100", "100 GB"), opt("250", "250 GB"), opt("500", "500 GB"), opt("1000", "1000 GB")],
        );
        let mut save = vec![limit, cleanup, shrink];
        // only when the graphics card makes AV1 (av1_ready, probed 15 s after start)
        if crate::lib_set::av1_ok() {
            save.push(self.sw("shrink_av1", "Shrink with AV1", "About half the size for the same picture. Copies, share links and Echo Cloud still get H.264, your own clouds the AV1 file."));
        }
        (
            "Storage".into(),
            "Where your clips are and how much room they may take.".into(),
            // a heading's button without an action is only words: the total
            vec![bxb("What's using space", &crate::library::fmt_size(self.total), "", vec![usage]), bx("Clips folder", place), bx("Save space", save)],
            "Favourites are never deleted or shrunk.".into(),
        )
    }

    pub(super) fn sharing_page(&self) -> Page {
        let copy = vec![
            self.sel(
                "copy_default",
                "Copy button",
                "A clip over this size is copied smaller, the original stays as it is. For another size once, use the arrow next to Copy or Ctrl+click.",
                vec![opt("full", "Full size"), opt("free", "Discord Free"), opt("basic", "Nitro Basic"), opt("nitro", "Nitro"), opt("custom", "Custom")],
            ),
            R {
                kind: "numbers",
                label: "Discord limits (MB)".into(),
                sub: "In case Discord changes them.".into(),
                opts: [("discord_free_mb", "Free"), ("discord_basic_mb", "Nitro Basic"), ("discord_nitro_mb", "Nitro"), ("discord_custom_mb", "Custom")].iter().map(|(k, n)| opth(k, &self.s(k), n)).collect(),
                ..Default::default()
            },
        ];
        let mut links = vec![
            self.sel(
                "link_days",
                "Links expire",
                "Anyone with the link can open the clip. An old link gets this time too when you copy it again.",
                days_opts(&[(0, "Never"), (1, "After 1 day"), (7, "After 7 days"), (14, "After 14 days"), (30, "After 30 days")]),
            ),
            self.sw("auto_copy_link", "Copy the link after uploading", ""),
        ];
        // kept with the profile on the server, like the rows in Settings > Community (community/privacy.rs)
        if let Some(value) = crate::community::privacy::card(&crate::community::privacy::got()) {
            let (c, (vtext, act2, key2, icon)) = (crate::community::privacy::card_parts().unwrap_or_default(), crate::library::newest_card(self.n("fps") as u32));
            let (sub, num, max) = (crate::community::privacy::said(&value).into(), crate::community::pics::at(&c.strip, 680, 0.0) as f32, crate::community::pics::at(&c.face, 80, 0.0) as f32); // the pictures' places, -1 = none
            links.push(R { kind: "cardparts", key: "co_card".into(), label: "How your links look in Discord".into(), sub, value, opts: c.parts, act: c.name, tint: c.tint, on: c.under, num, max, vtext, act2, key2, icon, ..Default::default() });
        }
        let mut style = self.sel(
            "watermark_style",
            "Logo",
            "Bottom right on exports, Discord-size copies, montages and GIFs. Never on recorded clips and full-size copies.",
            vec![opt("link", "Echo · echoclip.link"), opt("echo", "Echo"), opt("off", "Off (Free!)")],
        );
        // a saved "kimbo" (the old "By Kimbo" style, gone since 30 Nov 2026) is drawn as echoclip.link
        if style.value == "kimbo" {
            style.value = "link".into();
        }
        let sizes = echo_core::recorder::wmark::SIZES.map(|n| opt(&n.to_string(), &format!("{n}%")));
        let mark = vec![
            style,
            gone(self.sel("watermark_size", "Size", "On small copies it never gets too small to read.", sizes.to_vec()), self.s("watermark_style") == "off", "The watermark is off"),
            dim(self.sw("share_watermark", "Also on share links", "Over the video on the share page and on its picture in Discord."), self.s("watermark_style") == "off", "The watermark is off"),
        ];

        let off = !self.b("discord_presence");
        const NO: &str = "Show in Discord is off";
        let discord = vec![
            self.sw("discord_presence", "Show in Discord", "\"Playing Echo\" with the game you're clipping and a Get Echo button."),
            gone(self.sw("discord_game_only", "Only while playing", ""), off, NO),
            gone(self.sw("discord_details", "Show server and game mode", "Your FiveM server, and the mode in Counter-Strike 2 if its auto-clips are on."), off, NO),
        ];
        (
            "Sharing".into(),
            "What others get when you send them a clip.".into(),
            vec![bx("Copy", copy), bx("Share links", links), bx("Watermark", mark), bx("Discord status", discord)],
            String::new(),
        )
    }

    pub(super) fn cloud_page(&self) -> Page {
        // real (cloud.rs + Echo's cloud code). Space per account comes from cloud::load_info.
        let accs: Vec<Value> = self.v.get("cloud_accounts").and_then(|x| x.as_array()).cloned().unwrap_or_default();
        let ec = accs.iter().find(|a| a["provider"] == "echocloud");
        let size = |b: u64| crate::library::fmt_size(b);
        let ec_rows: Vec<R> = match ec {
            // Discord's blue button first (it needs no typing), email next to it - both skip passwords
            None => {
                let sign_in = self.button("Sign in", "5 GB free. No password needed.", "Continue with Discord", "ecdiscord");
                let more = self.button("Echo Premium", "50 GB, 250 GB, 500 GB or 1 TB.", "See plans", "ecplans");
                vec![R { btn2: "Sign in with email".into(), act2: "ecsignin".into(), ..sign_in }, more]
            }
            // Echo's drawEc: "Signed in · email", "X of Y used" + .ecbar, See plans / Manage plan (paid),
            // Manage space, Sign out, Delete account… - one row
            Some(a) => {
                let email = a["label"].as_str().map(|s| s.to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| self.s("ec_email"));
                let info = crate::cloud::space_of(a["id"].as_u64().unwrap_or(0) as u32);
                let (sub, num, err) = match &info {
                    Some((_, _, e)) if !e.is_empty() => (e.clone(), -1.0, true),
                    Some((u, t, _)) if *t > 0 => {
                        let p = *u as f32 / *t as f32;
                        (format!("{} of {} used{}", size(*u), size(*t), if p > 0.9 { " - almost full" } else { "" }), p, false)
                    }
                    Some(_) => ("Clips you upload go here".into(), -1.0, false),
                    None => ("Checking space…".into(), -1.0, false),
                };
                // a plan given by hand has nothing to manage
                let paid = matches!(info, Some((_, t, _)) if crate::ec_plan::to_manage(t));
                let mut rows = vec![R {
                    kind: "ecacct",
                    label: format!("Signed in · {email}"),
                    sub,
                    num,
                    vtext: if err { "err".into() } else { String::new() },
                    opts: {
                        let mut o = vec![
                            if paid { opt("ecmanage", "Manage plan") } else { opt("ecplans", "See plans") },
                            opt("ecspace", "Manage space"),
                            opt("ecsignout", "Sign out"),
                            opth("ecdelete", "Delete account…", "sm"),
                        ];
                        // 10 Nov: paid users see the plans too ("Plans" next to Manage plan)
                        if paid {
                            o.insert(1, opt("ecplans", "Plans"));
                        }
                        o
                    },
                    ..Default::default()
                }];
                // a plan that ends or is over: the clips that are only in the cloud, with one button to keep them
                if let Some((t, sub)) = crate::cloud::plan_end_note() {
                    rows.push(self.button(&t, &sub, "Download all", "ecdlall"));
                }
                rows.push(self.button("Deleted clips", "Get back what you deleted from Echo Cloud in the last 14 days.", "Open", "ecbin"));
                if crate::cloud_live::has_invites() {
                    let row = self.button("Invite a friend", &crate::cloud_live::invites::about(), crate::cloud_live::invites::button(), "ecinvite");
                    rows.push(R { key: "invites".into(), ..row });
                }
                if crate::cloud_live::can_be_invited() {
                    rows.push(self.button("Did a friend invite you?", "Add their invite. If you keep using Echo, you both get extra space.", "Add the invite", "ecinvite"));
                }
                rows
            }
        };
        let names = |p: &str| match p {
            "filen" => "Filen",
            "gdrive" => "Google Drive",
            "mega" => "MEGA",
            "pcloud" => "pCloud",
            "webdav" => "WebDAV server",
            "sftp" => "SFTP server",
            "s3" => "S3 storage",
            "folder" => "Folder / NAS",
            _ => "Cloud",
        };
        let own_accs: Vec<&Value> = accs.iter().filter(|a| a["provider"] != "echocloud").collect();
        // Echo (compared side by side, night 9 Nov): a "Connected to …" line with the total + Sign out of all,
        // then one line per account: service name, its label below, "X of Y" on the right, Remove
        let mut own: Vec<R> = vec![];
        if !own_accs.is_empty() {
            let mut svc: Vec<&str> = own_accs.iter().map(|a| names(a["provider"].as_str().unwrap_or(""))).collect();
            svc.dedup();
            let (mut u, mut t) = (0u64, 0u64);
            // some servers don't say how full they are: then there's nothing to wait for
            let checked = own_accs.iter().all(|a| crate::cloud::space_of(a["id"].as_u64().unwrap_or(0) as u32).is_some());
            for a in &own_accs {
                if let Some((au, at, _)) = crate::cloud::space_of(a["id"].as_u64().unwrap_or(0) as u32) {
                    u += au;
                    t += at;
                }
            }
            own.push(self.button(
                &format!("Connected to {}", svc.join(", ")),
                &if t > 0 { format!("{} of {} used in total", size(u), size(t)) } else if checked { String::new() } else { "Checking space…".into() },
                "Sign out of all",
                "cloudoff",
            ));
        }
        own.extend(own_accs.iter().map(|a| {
            let label = a["label"].as_str().unwrap_or("");
            let mut r = self.button(names(a["provider"].as_str().unwrap_or("")), label, "Remove", &format!("cloudrm:{}", a["id"].as_u64().unwrap_or(0)));
            r.vtext = match crate::cloud::space_of(a["id"].as_u64().unwrap_or(0) as u32) {
                Some((_, _, e)) if !e.is_empty() => format!("Couldn't check: {e}"),
                Some((u, t, _)) if t > 0 => format!("{} of {}", size(u), size(t)),
                Some((u, _, _)) if u > 0 => format!("{} used", size(u)),
                _ => String::new(),
            };
            r
        }));
        own.push(R {
            kind: "buttons",
            label: "Add a cloud".into(),
            sub: "MEGA gives you 20 GB for free, Google Drive 15 GB (or your Google One space) and Filen 10 GB. Your own server or NAS works too. You can add several accounts.".into(),
            opts: vec![opt("cloud:gdrive", "Google Drive"), opt("cloud:mega", "MEGA"), opt("cloud:filen", "Filen"), opt("cloud:pcloud", "pCloud"), opt("cloud:own", "Own server…")],
            ..Default::default()
        });
        // Echo's #megarow - the login fields of the cloud being added (cloud.rs open_form)
        if let Some((t, h)) = crate::cloud::login_info() {
            own.push(R { kind: "login", label: t, sub: h, ..Default::default() });
        }
        // Echo's drawCloudLock (the health line points here) - above the cloud list
        if echo_core::recorder::CLOUD_LOCKED.load(std::sync::atomic::Ordering::Relaxed) {
            let mut lock = self.button(
                "Echo can't unlock your cloud logins",
                "The password that protects them on this PC is gone. This can happen when the Flatpak version of Echo signs in to a cloud too. Uploads, downloads and the cloud list don't work until you connect again. Your clips stay in the clouds and on this PC.",
                "Sign out and start over",
                "cloudlock",
            );
            lock.key = "red".into();
            own.insert(0, lock);
        }
        let mut sync = vec![self.sel(
            "cloud_upload",
            "Upload by itself",
            "Everything else: the cloud button on a clip or in the player.",
            vec![opt("off", "Nothing"), opt("favs", "Favourites"), opt("game", "Every new clip when the game closes"), opt("all", "Every new clip right away")],
        )];
        // Echo's #ctrow (fillCloudTargets): only with 2+ clouds; the options are the connected clouds
        if accs.len() > 1 {
            let mut o = vec![opt("", if own_accs.len() > 1 { "Your own clouds (the one with the most free space)" } else { "Your own cloud (Echo Cloud only for share links)" })];
            for a in &accs {
                if a["provider"] == "echocloud" {
                    o.push(opt("echocloud", "Echo Cloud first (then the others when it's full)"));
                } else {
                    let label = a["label"].as_str().unwrap_or("");
                    o.push(opt(&a["id"].as_u64().unwrap_or(0).to_string(), &format!("{}{}", names(a["provider"].as_str().unwrap_or("")), if label.is_empty() { String::new() } else { format!(" · {label}") })));
                }
            }
            sync.push(self.sel("cloud_target", "Upload new clips to", "When Echo Cloud is full, they go to your other clouds.", o));
        }
        let mut free = self.sw("cloud_free_after", "Free up space after uploading", "Delete clips from this PC once they uploaded by themselves. They stay in your library and play from the cloud. With Echo Cloud only a smaller copy is left.");
        free.dep = matches!(self.s("cloud_upload").as_str(), "" | "off");
        free.why = if free.dep { "Nothing uploads by itself".into() } else { String::new() };
        sync.push(free);
        sync.push(self.sel("cloud_max_gb", "Cloud limit", "Over this, the oldest clips from this PC are deleted from the cloud. Favourites, clips with a share link and clips from your other PCs stay.",
            vec![opt("0", "Off"), opt("5", "5 GB"), opt("10", "10 GB"), opt("25", "25 GB"), opt("50", "50 GB"), opt("100", "100 GB"), opt("250", "250 GB"), opt("500", "500 GB"), opt("1000", "1000 GB")]));
        let mut p1440 = self.sw("cloud_1440", "1440p in Echo Cloud", "Keep clips recorded in 1440p or more in 1440p, also behind share links, instead of 1080p. They take more of your space. Only new uploads change.");
        p1440.dep = echo_core::recorder::ec_premium() != Some(true);
        p1440.why = if p1440.dep { "Part of Echo Premium".into() } else { String::new() };
        if accs.iter().any(|a| a["provider"] == "echocloud") {
            sync.push(p1440);
        }
        sync.push(self.sel(
            "up_limit",
            "Upload speed",
            "The most uploads and share links may use. Lower it if games or calls lag while a clip uploads.",
            days_opts(&[(0, "Unlimited"), (100, "100 Mbit/s"), (50, "50 Mbit/s"), (25, "25 Mbit/s"), (10, "10 Mbit/s"), (5, "5 Mbit/s")]),
        ));
        let others = self.sw("cloud_download", "Get clips from my other PCs", "Download what they uploaded, every 5 minutes. When off, those clips stay in the cloud and play from there.");
        (
            "Cloud".into(),
            "Keep clips online and watch them from anywhere.".into(),
            vec![bx("Echo Cloud", ec_rows), bxb("Uploading", "Sync now", "syncnow", sync), bx("Your other PCs", vec![others]), bx("Your own storage", own)],
            "\"Free up space on this PC\" in a clip's cloud menu keeps that clip only in the cloud. Echo downloads it again when you edit it.".into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::order::tests::store;
    use super::*;

    fn row(p: Page, key: &str) -> R {
        p.2.into_iter().flat_map(|b| b.rows).find(|r| r.key == key).unwrap_or_default()
    }

    #[test]
    fn the_size_goes_with_the_watermark() {
        let mut s = store("mark");
        assert!(!row(s.sharing_page(), "watermark_size").gone && !row(s.sharing_page(), "share_watermark").dep);
        s.v.insert("watermark_style".into(), "off".into());
        assert!(row(s.sharing_page(), "watermark_size").gone && row(s.sharing_page(), "share_watermark").dep);
        // the style of an older version is drawn as the one with the address
        s.v.insert("watermark_style".into(), "kimbo".into());
        assert_eq!(row(s.sharing_page(), "watermark_style").value, "link");
    }

    #[test]
    fn nothing_is_deleted_after_an_upload_that_never_comes() {
        let mut s = store("free");
        s.v.insert("cloud_upload".into(), "off".into());
        assert!(row(s.cloud_page(), "cloud_free_after").dep);
        s.v.insert("cloud_upload".into(), "favs".into());
        assert!(!row(s.cloud_page(), "cloud_free_after").dep);
    }
}
