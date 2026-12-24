// How often a plan is paid, in our own words: "month", "quarter" (every 3 months) or "year". Polar has no quarter: a plan paid
// every 3 months is recurring_interval "month" with recurring_interval_count 3. Everything on the server that asks how
// long one payment lasts asks here, so a new length is added in one place.

/// how many months one payment lasts
export const MONTHS = { month: 1, quarter: 3, year: 12 };
const KNOWN = { "1 month": "month", "3 month": "quarter", "1 year": "year" };
const told = new Set();   // the ones already in the log, once for each copy of the Worker

/// Polar's product or subscription -> "month" | "quarter" | "year", or null (paid once, or a length we don't have). Both carry the interval and
/// its count (API 2026-10); with several given, the first one that has both counts: intervalOf(subscription, its product).
/// An interval without a count, as older data has it, is every one of them.
export function intervalOf(...from) {
  const on = from.filter((x) => x && x.recurring_interval), x = on.find((o) => o.recurring_interval_count) || on[0];
  if (!x) return null;
  const said = `${Number(x.recurring_interval_count ?? 1)} ${x.recurring_interval}`;
  if (Object.hasOwn(KNOWN, said)) return KNOWN[said];
  if (!told.has(said)) { told.add(said); console.log("polar: a plan with an interval we don't have:", said); }
  return null;
}

/// What stays of a plan each month, in cents: without the VAT (25 %, Denmark's) and Polar's fee on the whole price (5 %, 1.5 % more for most cards), and
/// 0.50 for each payment, so a plan paid once a year loses that once a year. months = how long one payment lasts
export const monthLeft = (cents, months) => Math.max(0, cents / 1.25 - cents * 0.065 - 50 / (months || 1));
