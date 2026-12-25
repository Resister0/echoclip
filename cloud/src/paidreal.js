// What really stays of a plan each month. Polar says with every payment how much of it was VAT and what it took itself, so the Money page
// counts with those: one buyer has no VAT in the price, another 23 %, and until 25 Dec 2026 everybody was counted at Denmark's 25 %.
// A payment from before that has no such numbers (-1) and is worked out the old way, and the page says for how many that is.

/// the two numbers in the supporters table, in cents of the payment's currency, -1 = not known
export const REAL_COLUMNS = [["tax", "INTEGER NOT NULL DEFAULT -1"], ["fee", "INTEGER NOT NULL DEFAULT -1"]];

// Polar can take its fee in another currency than the one that was paid, so that one is about right
const PER_EUR = { EUR: 1, DKK: 7.46, USD: 1.16 };

/// What went off one of Polar's orders before it was ours: { tax, fee }. tax = the VAT inside our price. Polar's "location based" prices have it inside
/// everywhere but in the US, Canada and India: there it comes on top, the buyer pays it extra and nothing goes off (0).
/// A fee of 0 is one Polar hasn't worked out yet: not known
export function realOf(o) {
  const cur = String(o.currency || "eur").toUpperCase(), of = String(o.platform_fee_currency || cur).toUpperCase(), fee = Number(o.platform_fee_amount) || 0;
  const rate = of === cur ? 1 : PER_EUR[cur] / PER_EUR[of], all = Number.isInteger(o.tax_amount) && o.tax_amount >= 0 ? o.tax_amount : -1;
  // the price after a discount, less what is left without tax = the part of the tax that was inside it
  const inside = Number.isInteger(o.subtotal_amount) && Number.isInteger(o.net_amount) ? o.subtotal_amount - (Number(o.discount_amount) || 0) - o.net_amount : all;
  return { tax: all < 0 ? -1 : Math.min(all, Math.max(0, inside)), fee: fee > 0 && rate > 0 ? Math.round(fee * rate) : -1 };
}

/// One plan's month in cents: { vat, fee, left, realVat, realFee }. cents = its price a month with the VAT in it, pay = its last payment
/// { months, cents (without VAT), tax (the VAT that was in the price), fee }. Not known: 25 % VAT, and 6.5 % of the price + 0.50 for each payment (5 %, 1.5 % more for most cards)
export function monthOf(cents, pay) {
  const p = pay || {}, months = p.months || 1, whole = (p.cents || 0) + p.tax, realVat = p.tax >= 0 && whole > 0;
  // after a change of plan the last payment was only the difference, and its fee isn't the one of a normal month
  const realFee = realVat && p.fee > 0 && Math.abs(whole - cents * months) <= cents * months * 0.02;
  const vat = realVat ? cents * p.tax / whole : cents - cents / 1.25, fee = realFee ? p.fee / months : cents * 0.065 + 50 / months;
  return { vat, fee, left: Math.max(0, cents - vat - fee), realVat, realFee };
}
