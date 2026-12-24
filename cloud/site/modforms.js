// What a moderator is asked before something happens: the words, the fields and the button, one place for the website (modkit.js)
// and for Echo, which gets them from the server (cloud/src/modmenu.js). Only data in here, no page and no server.
const WHY = ["Somebody else's clip", "Hate or harassment", "Sexual content", "Violence or gore", "Spam or scam", "Private information"];
const why = (on = true) => ({ k: "why", label: on ? "Why (the person reads it)" : "Why (only moderators read it)", ph: "Short and plain", ...(on ? { quick: WHY } : {}) });
const mail = { k: "mail", type: "check", label: "Tell them by mail", on: true };
const check = (k, label, on = false) => ({ k, type: "check", label, on });
/// the parts of a profile that can be cleared
export const PARTS = [["picture", "Picture"], ["name", "Name (becomes the @name)"], ["bio", "Text"], ["color", "Colours"], ["pins", "Clips on the page"], ["look", "Background, banner, moving picture and boxes"]];
export const ROLES = [["", "No role"], ["helper", "Helper: reports, hiding, notes"], ["mod", "Moderator: also suspends, renames, removes"], ["admin", "Admin: also echoclip.link/admin"]];
const form = (title, text, fields, button, danger = false) => ({ title, text, fields, button, danger });

/// fields: [{ k, label, type: "check" | "select" | nothing (a line of text), options, on, ph, max, quick }]. who = their @name without the @
export const FORMS = {
  hide: () => form("Hide this link", "It stops working. You can bring it back. The clip stays with its owner.", [why(), mail], "Hide link", true),
  restore: () => form("Bring this link back", "", [why(false)], "Bring back"),
  rmshare: () => form("Remove this link for good", "Can't be undone. Hiding is usually enough.", [], "Remove link", true),
  hidea: () => form("Take down this album", "Its link stops working. The clips on it keep their own links, report or hide those one by one.", [why(), mail], "Take it down", true),
  showa: () => form("Bring this album back", "", [why(false)], "Bring back"),
  hidec: () => form("Hide this comment", "Nobody but its writer sees it. You can bring it back.", [why(), mail], "Hide comment", true),
  showc: () => form("Bring this comment back", "", [why(false)], "Bring back"),
  unlist: () => form("Take off the Community page", "Its owner can't put it back. The link keeps working for the people who have it.", [why(), mail], "Take it off", true),
  clean: (who, on) => form(`Clear parts of @${who}`, "", [...PARTS.map(([k, label]) => check(k, label, on === k)), why(), mail], "Clear", true),
  suspend: (name, forGood) => form(`Suspend ${name}`, "They can't share clips or change their profile. Recording, their clips and their Echo Cloud space keep working.", [
    { k: "days", label: "For", type: "select", options: [["1", "1 day"], ["3", "3 days"], ["7", "7 days"], ["14", "14 days"], ["30", "30 days"], ...(forGood ? [["-1", "For good"]] : [])] },
    why(), check("hide", "Hide all their links and their profile until then"), mail], "Suspend", true),
  lift: (name) => form(`Lift the suspension of ${name}`, "Links hidden with it work again.", [why(false)], "Lift it"),
  warn: (name) => form(`Write to ${name}`, "A mail from Echo's moderators. You don't see the address; answers go to Echo's support.", [{ k: "why", label: "Message", ph: "What it's about" }], "Send"),
  rename: (who) => form(`Change @${who}`, "", [{ k: "to", label: "New @name", ph: "empty = a random one (user_123456)", max: 21 }, check("block_old", `Nobody can take @${who} again`, true)], "Change @name"),
  nick: (who, now) => form(`Change @${who}'s name`, "The name shown big on their profile, their clips and comments. Empty = their @name.", [{ k: "name", label: "Name", ph: now || who, max: 32 }, { k: "why", label: "Why (optional, goes in the mail)", ph: "Short and plain" }, check("mail", "Mail them")], "Change name"),
  rmprof: (who) => form(`Remove @${who}'s profile`, "Page, picture, pins and follows are gone. Their clips and links stay.", [check("block", `Nobody can take @${who} again`, true)], "Remove profile", true),
  // given = the badges they have, list = the ones this moderator may give: [[id, name]]
  badges: (name, given, list) => form(`Badges of ${name}`, "Shown on their profile, in Echo and on their name card.", list.map(([k, label]) => check(k, label, given.includes(k))), "Save"),
  // the role they have stands first
  role: (name, now) => form(`Role of ${name}`, "They see the moderation bar and /mod while they have one.", [{ k: "role", label: "Role", type: "select", options: [ROLES.find((o) => o[0] === now) || ROLES[0], ...ROLES.filter((o) => o[0] !== now)] }], "Save"),
};
