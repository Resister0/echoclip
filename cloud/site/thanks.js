// The thank-you page after a tip (/thanks?tip=...): asks the server to finish the payment with PayPal and shows what came
// back. Signed in on this site, the tip goes on that account and its profile gets the Tipped Echo badge.
(() => {
  const $ = (id) => document.getElementById(id), tip = new URLSearchParams(location.search).get("tip") || "";
  let token = ""; try { token = localStorage.getItem("echo_site_token") || ""; } catch { /* private window */ }
  const post = async (path, b) => {
    const r = await fetch(path, { method: "POST", headers: { "content-type": "application/json", ...(token ? { authorization: "Bearer " + token } : {}) }, body: JSON.stringify(b) });
    const x = await r.json().catch(() => ({}));
    if (!r.ok) throw new Error(x.error || "Something went wrong. Reload this page in a minute.");
    return x;
  };
  const say = (h, p, acts) => {
    $("t-h").textContent = h; $("t-p").textContent = p;
    $("t-acts").replaceChildren(...acts.map(([text, href], i) => { const a = document.createElement("a"); a.className = "btn " + (i ? "s" : "p"); a.href = href; a.textContent = text; return a; }));
    $("t-acts").hidden = !acts.length;
  };
  const signIn = "/signin?next=" + encodeURIComponent("/thanks?tip=" + tip);
  post("/tip/done", { tip }).then((x) => {
    const sum = new Intl.NumberFormat("en-IE", { style: "currency", currency: x.currency }).format(x.cents / 100);
    $("tip").classList.remove("wait"); $("t-sum").textContent = sum;
    $("t-day").textContent = new Date(x.at * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" });
    $("t-try").hidden = !x.test; $("t-open").hidden = !x.canOpen;
    if (x.state !== "paid" && x.state !== "pending") {
      $("t-w").textContent = "Not paid";
      return say("This tip wasn't paid", "PayPal didn't take any money. You can try again, or just leave it.", [["Try again", "/pricing#tip"], ["Back to Echo", "/"]]);
    }
    $("t-w").textContent = "Your tip";
    if (x.number) { $("t-nr").hidden = false; $("t-nr").lastElementChild.textContent = x.number; }
    $("t-badge").hidden = false;
    const waits = x.state === "pending";
    $("t-bt").textContent = x.badge === "given" ? "On the profile of the account this tip belongs to."
      : x.badge === "free" ? "Sign in and it goes on your profile."
      : waits ? "Goes on your profile once PayPal is done."
      : x.handle ? "On your profile now." : "Shows as soon as you make a profile.";
    const see = x.badge === "free" ? [["Sign in for the badge", signIn], ["Back to Echo", "/"]]
      : x.badge === "mine" ? [x.handle ? ["See your profile", "/u/" + x.handle] : ["Make your profile", "/customize"], ["Back to Echo", "/"]] : [["Back to Echo", "/"]];
    if (waits) return say("Thank you for the tip", "PayPal is still checking the payment, which can take a few days. There's nothing more to do.", see);
    say("Thank you for the tip", `Your ${sum} helps keep Echo free. PayPal sends you a receipt by email.`, see);
  }).catch((e) => {
    $("t-card").hidden = true;
    say("We couldn't check your tip", e.message, [["Try again", location.href], ["Back to Echo", "/"]]);
  });
  $("t-open").onclick = async (e) => {
    const b = e.currentTarget; b.disabled = true;
    try { await post("/tip/open", {}); b.textContent = "Open for everyone within a minute"; } catch (err) { b.textContent = err.message; b.disabled = false; }
  };
})();
