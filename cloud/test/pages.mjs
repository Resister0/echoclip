// Writes the five test profiles as GET /app/page answers them to prototype-native/testdata/pages.json, for Echo's own tests.
//   node cloud/test/pages.mjs
import { mkdirSync, writeFileSync } from "node:fs";
import { FIVE, handleOf, testSite } from "./testsite.mjs";

const site = await testSite(), out = {};
for (const k of FIVE) out[k] = await (await site.get(`/app/page?u=${handleOf(k)}`)).json();
const dir = new URL("../../prototype-native/testdata/", import.meta.url);
mkdirSync(dir, { recursive: true });
writeFileSync(new URL("pages.json", dir), JSON.stringify(out, null, 1) + "\n");
