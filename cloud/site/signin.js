// echoclip.link/signin: the email, then the 6-digit code. The session stays in this browser.
(() => {
  const $ = (id) => document.getElementById(id), KEY = "echo_site_token";
  // back to where the person came from, only ever a page of this site
  const want = new URLSearchParams(location.search).get("next") || "";
  const next = /^\/(?![\/\\])[\w\-./?=%&@#]*$/.test(want) && !/^\/signin/.test(want) ? want : "/";
  let email = "";
  const err = (t) => { $("si-err").textContent = t || ""; };
  const send = async (path, b) => {
    try {
      const r = await fetch(path, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(b) });
      const x = await r.json().catch(() => ({}));
      return r.ok ? { x } : { no: x.error || "That didn't work. Try again in a moment." };
    } catch { return { no: "Couldn't reach echoclip.link. Try again in a moment." }; }
  };
  const busy = (form, on) => form.querySelectorAll("button, input").forEach((e) => { e.disabled = on; });
  const cd = $("cd"), boxes = [...document.querySelectorAll(".si__code span")];
  const draw = () => {
    cd.value = cd.value.replace(/\D/g, "").slice(0, 6);
    cd.setSelectionRange(cd.value.length, cd.value.length);   // typing always goes on at the end
    boxes.forEach((b, i) => {
      b.textContent = cd.value[i] || "";
      b.classList.toggle("on", document.activeElement === cd && i === Math.min(cd.value.length, 5));
    });
  };
  const first = [$("si-h").textContent, $("si-lead").textContent];
  const step = (code) => {
    $("si-mail").hidden = $("si-new").hidden = code; $("si-code").hidden = $("si-again").hidden = !code; err();
    $("si-dc").hidden = code || !discordOn;
    $("si-h").textContent = code ? "Type the code" : first[0];
    $("si-lead").textContent = code ? `Six numbers, on their way to ${email}. Good for 10 minutes.` : first[1];
    cd.value = ""; $(code ? "cd" : "em").focus(); draw();
  };
  const ask = async () => {
    err(); busy($("si-mail"), true);
    const r = await send("/auth/start", { email });
    busy($("si-mail"), false);
    if (r.no) { err(r.no); return false; }
    return true;
  };
  let discordOn = false;
  // "Continue with Discord" only once the server has it set up (server: discordauth.js); it comes back signed in
  fetch("/auth/discord/ready").then((r) => r.json()).then((x) => {
    if (!x.ready) return;
    $("si-dc-a").href = `/auth/discord?next=${encodeURIComponent(next)}`;
    $("si-dc").hidden = !$("si-code").hidden;
    first[1] = "Use your Discord account, or we send you a code by email. There is no password to remember or lose.";
    if ($("si-code").hidden) $("si-lead").textContent = first[1];
    discordOn = true;
  }).catch(() => {});
  $("si-mail").onsubmit = async (e) => { e.preventDefault(); email = $("em").value.trim(); if (await ask()) step(true); };
  let going = false;
  $("si-code").onsubmit = async (e) => {
    e.preventDefault();
    if (going) return;
    going = true; err(); busy(e.target, true);
    const r = await send("/auth/verify", { email, code: cd.value, site: true });
    going = false; busy(e.target, false);
    if (r.no || !r.x.token) { cd.value = ""; cd.focus(); draw(); return err(r.no || "That didn't work. Try again in a moment."); }
    try { localStorage.setItem(KEY, r.x.token); sessionStorage.removeItem("echo_site_me"); } catch { return err("This browser keeps no sign-ins (private window, or storage switched off)."); }
    // somebody new starts with their profile, unless they were on their way somewhere
    location.href = r.x.made && next === "/" ? "/customize" : next;
  };
  cd.oninput = () => { draw(); if (cd.value.length === 6) $("si-code").requestSubmit(); };
  cd.onfocus = cd.onblur = cd.onclick = cd.onkeyup = draw;
  $("si-resend").onclick = async () => {
    const b = $("si-resend");
    b.disabled = true;
    const ok = await ask();
    b.textContent = ok ? "sent again" : "send a new one";
    setTimeout(() => { b.disabled = false; b.textContent = "send a new one"; }, ok ? 30000 : 3000);
    cd.focus();
  };
  $("si-back").onclick = () => step(false);

  // three columns of clips, each list three times so the loop has no seam, on a tall window too
  const wide = matchMedia("(min-width: 901px)"), P = ["cs1", "sw1", "ow1", "mc1", "gi1", "ow2", "eve", "mc2", "sw2"];
  const wall = () => {
    const w = $("si-wall");
    if (!wide.matches || w.firstChild) return;
    const pic = (n) => `<img src="/img/clip-${n}.webp" srcset="/img/clip-${n}-300.webp 300w, /img/clip-${n}.webp 405w, /img/clip-${n}-810.webp 810w" sizes="calc(18vw + 43px)" alt="" width="405" height="228">`;
    w.innerHTML = `<div>${[0, 4, 7].map((o) => { const c = P.map((_, i) => pic(P[(i + o) % P.length])).join(""); return `<div>${c}${c}${c}</div>`; }).join("")}</div>`;
    // shown once every picture is there, so there are no holes
    Promise.allSettled([...w.querySelectorAll("img")].map((i) => i.decode())).then(() => w.classList.add("on"));
  };
  wall(); wide.addEventListener("change", wall);
  try { if (localStorage.getItem(KEY)) location.replace(next); } catch { /* private window */ }
})();
