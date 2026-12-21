// Stand-ins for PayPal, Polar and NOWPayments, for the tests and the local test server: they answer like the real ones for the few calls
// the server makes, and keep what they were asked. Nothing reaches the internet.
export function payStand() {
  const S = { orders: new Map(), calls: [], down: false, next: "COMPLETED", change: null, checkouts: new Map(), invoices: new Map(), coins: new Map(), n: 0 };
  /// somebody pays an invoice with a coin: the payment NOWPayments would answer about
  S.coin = (invoice, status = "finished", more = {}) => {
    const v = S.invoices.get(String(invoice)), id = 6000000000 + ++S.n;
    const c = { payment_id: id, payment_status: status, invoice_id: Number(v.id), order_id: v.b.order_id, price_amount: v.b.price_amount, price_currency: "eur", pay_amount: 0.1, actually_paid: status === "waiting" ? 0 : 0.1, pay_currency: "ltc", ...more };
    S.coins.set(String(id), c); return c;
  };
  const ok = (j, status = 200) => new Response(JSON.stringify(j), { status, headers: { "content-type": "application/json" } });
  S.fetch = async (url, init = {}) => {
    const u = new URL(String(url)), m = init.method || "GET", b = init.body && String(init.body).startsWith("{") ? JSON.parse(init.body) : null;
    S.calls.push({ host: u.hostname, what: `${m} ${u.pathname}`, body: b, once: (init.headers || {})["paypal-request-id"] });
    if (S.down) return ok({ name: "INTERNAL_SERVER_ERROR" }, 500);
    if (u.hostname === "api.polar.sh" && u.pathname === "/v1/products/") return ok({ items: S.products || [] });
    if (u.hostname === "api.polar.sh") { const c = S.checkouts.get(u.pathname.split("/").pop()); return c ? ok(c) : ok({ detail: "Not found" }, 404); }
    if (u.hostname === "api.nowpayments.io") {
      if (!(init.headers || {})["x-api-key"]) return ok({ message: "Invalid api key" }, 403);
      if (u.pathname === "/v1/invoice") { const id = String(4000000000 + ++S.n); S.invoices.set(id, { id, b }); return ok({ id, invoice_url: `https://nowpayments.io/payment/?iid=${id}` }); }
      const c = S.coins.get(u.pathname.split("/").pop());
      return c ? ok(c) : ok({ message: "Payment not found" }, 404);
    }
    if (!/^api-m\.(sandbox\.)?paypal\.com$/.test(u.hostname)) return null;
    if (u.pathname === "/v1/oauth2/token") return ok({ access_token: "tok" });
    if (u.pathname === "/v2/checkout/orders") {
      const id = `ORDER${String(++S.n).padStart(12, "0")}`, test = u.hostname.includes("sandbox");
      S.orders.set(id, { id, status: "PAYER_ACTION_REQUIRED", said: true, unit: b.purchase_units[0], back: b.payment_source.paypal.experience_context, capture: null });
      return ok({ id, status: "PAYER_ACTION_REQUIRED", links: [{ rel: "self", href: "https://api-m.paypal.com/x" }, { rel: "payer-action", href: `https://www.${test ? "sandbox." : ""}paypal.com/checkoutnow?token=${id}` }] });
    }
    const cap = u.pathname.match(/^\/v2\/payments\/captures\/(\w+)$/);
    if (cap) { const o = [...S.orders.values()].find((x) => x.capture && x.capture.id === cap[1]); return o ? ok(o.capture) : ok({ name: "RESOURCE_NOT_FOUND" }, 404); }
    const [, id, take] = u.pathname.match(/^\/v2\/checkout\/orders\/(\w+)(\/capture)?$/) || [], o = S.orders.get(id);
    if (!o) return ok({ name: "RESOURCE_NOT_FOUND" }, 404);
    if (take) {
      if (o.capture) return ok({ name: "UNPROCESSABLE_ENTITY", details: [{ issue: "ORDER_ALREADY_CAPTURED" }] }, 422);
      if (!o.said) return ok({ name: "UNPROCESSABLE_ENTITY", details: [{ issue: "ORDER_NOT_APPROVED" }] }, 422);
      o.capture = { id: `CAP${id.slice(5)}`, status: S.next, amount: { ...o.unit.amount }, custom_id: o.unit.custom_id };
      if (S.change) S.change(o.capture);
      o.status = "COMPLETED";
    }
    return ok({ id, status: o.status, purchase_units: [{ custom_id: o.unit.custom_id, ...(o.capture ? { payments: { captures: [o.capture] } } : {}) }] });
  };
  return S;
}
