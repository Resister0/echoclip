// The thank-you page after paying with crypto (/thanks?coin=...). Coins take minutes to arrive, so it asks the server every 12 seconds until
// the payment is through. The payment counts without this page too.
(() => {
  const $ = (id) => document.getElementById(id), q = new URLSearchParams(location.search), coin = q.get("coin") || "", np = q.get("NP_id") || "";
  let token = ""; try { token = localStorage.getItem("echo_site_token") || ""; } catch { /* private window */ }
  const post = async (path, b) => {
    const r = await fetch(path, { method: "POST", headers: { "content-type": "application/json", ...(token ? { authorization: "Bearer " + token } : {}) }, body: JSON.stringify(b) });
    const x = await r.json().catch(() => ({}));
    if (!r.ok) throw Object.assign(new Error(x.error || "Something went wrong. Reload this page in a minute."), { status: r.status });
    return x;
  };
  const say = (h, p, acts = []) => {
    $("c-h").textContent = h; $("c-p").textContent = p;
    $("c-acts").replaceChildren(...acts.map(([text, href], i) => { const a = document.createElement("a"); a.className = "btn " + (i ? "s" : "p"); a.href = href; a.textContent = text; return a; }));
    $("c-acts").hidden = !acts.length;
  };
  const day = (t) => new Date(t * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" });
  const row = (id, text) => { $(id).hidden = !text; $(id).lastElementChild.textContent = text || ""; };
  const home = ["Back to Echo", "/"], started = Date.now();
  let drawn = "";
  function draw(x) {
    const now = JSON.stringify(x); if (now === drawn) return; drawn = now;
    const plan = x.kind === "plan", size = x.gb >= 1000 ? `${x.gb / 1000} TB` : `${x.gb} GB`, paid = x.state === "paid";
    $("coin").classList.toggle("wait", !paid);
    $("c-sum").textContent = new Intl.NumberFormat("en-IE", { style: "currency", currency: x.currency }).format(x.cents / 100);
    $("c-for").textContent = plan ? `Echo Premium, ${size}, ${x.months === 12 ? "one year" : `${x.months} months`}` : "A tip for Echo";
    $("c-with").textContent = `${x.coin ? x.coin.toUpperCase() : "Crypto"}, through NOWPayments`;
    $("c-day").textContent = day(x.at); $("c-w").textContent = paid ? "You paid" : "Your payment";
    row("c-till", x.until ? day(x.until) : ""); row("c-nr", x.number);
    $("c-tip").hidden = plan || x.state === "back"; $("c-plan").hidden = !plan || x.state === "back"; $("c-own").hidden = !x.canOpen;
    $("c-bt").textContent = x.badge === "given" ? "On the profile of the account this tip belongs to." : x.badge === "free" ? "Sign in and it goes on your profile."
      : !paid ? "Goes on your profile once the payment is here." : x.handle ? "On your profile now." : "Shows as soon as you make a profile.";
    const signIn = ["Sign in for the badge", "/signin?next=" + encodeURIComponent("/thanks?coin=" + coin)];
    const see = !plan && x.badge === "free" ? [signIn, home] : x.badge === "mine" ? [x.handle ? ["See your profile", "/u/" + x.handle] : ["Make your profile", "/customize"], home] : [home];
    if (x.state === "back") return say("This payment was sent back", "Nothing is open any more. Questions? support@echoclip.link", [home]);
    if (x.state === "review") return say("We're looking at your payment", "Not exactly the price arrived, so a person checks it, usually within a day. Nothing is lost. Questions? support@echoclip.link", [home]);
    if (x.state === "moving") return say("Your payment is on its way", `It usually takes 2 to 20 minutes, depending on the coin. You can close this page, ${plan ? "your space" : "the rest"} comes by itself.`, [home]);
    if (!paid) return say("Waiting for your payment", "It shows here a minute or two after you sent it. You can close this page, it arrives without it too.", [["Back to the plans", "/pricing"], home]);
    if (plan) return say("Thank you for getting Echo Premium", `Your ${size} are ready. Echo shows the new space within a minute. It doesn't renew by itself, and we email you before it ends.`, [["Customise your profile", "/customize"], home]);
    say("Thank you for the tip", "It helps keep Echo free.", see);
  }
  async function look() {
    let again = 12000;
    try {
      const x = await post("/coin/done", { coin, np });
      draw(x);
      if (!["new", "moving"].includes(x.state)) return;
    } catch (e) {
      if (e.status === 404) { $("c-card").hidden = true; say("There's no payment here", "The address of this page isn't complete. If you paid, it arrives without this page. Questions? support@echoclip.link", [home]); return; }
      if (!drawn) say("We couldn't look up your payment", e.message);
      again = 60000;
    }
    // an hour of asking is enough: the server goes on by itself
    const next = () => (document.hidden ? setTimeout(next, 3000) : look());
    if (Date.now() - started < 3600e3) setTimeout(next, again);
  }
  look();
  $("c-open").onclick = async (e) => {
    const b = e.currentTarget; b.disabled = true;
    try { await post("/coin/open", {}); b.textContent = "Open for everyone within a minute"; } catch (err) { b.textContent = err.message; b.disabled = false; }
  };
})();
