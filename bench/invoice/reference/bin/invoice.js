#!/usr/bin/env node
const fs = require('node:fs');
function fail(msg, code = 1) { process.stderr.write(msg + '\n'); process.exit(code); }
const rh = (n, d) => Math.floor((2 * n + d) / (2 * d)); // round half up, n>=0
const args = process.argv.slice(2);
let tier = 'none'; const pos = [];
for (let i = 0; i < args.length; i++) {
  if (args[i] === '--customer-tier') { tier = args[++i]; } else pos.push(args[i]);
}
if (pos.length !== 2) fail('usage: invoice ORDERS.csv PRICES.json [--customer-tier gold|silver|none]', 2);
if (!['gold', 'silver', 'none'].includes(tier)) fail('invalid --customer-tier: ' + tier);
let prices, csv;
try { prices = JSON.parse(fs.readFileSync(pos[1], 'utf8')); } catch (e) { fail('cannot read prices ' + pos[1] + ': ' + e.message); }
try { csv = fs.readFileSync(pos[0], 'utf8'); } catch (e) { fail('cannot read orders ' + pos[0] + ': ' + e.message); }
if (csv.charCodeAt(0) === 0xFEFF) csv = csv.slice(1);
function parseCsv(text) {
  const rows = []; let row = [], f = '', q = false, line = 1, start = 1, any = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (q) { if (c === '"') { if (text[i + 1] === '"') { f += '"'; i++; } else q = false; } else f += c; continue; }
    if (c === '"') { q = true; any = true; }
    else if (c === ',') { row.push(f); f = ''; any = true; }
    else if (c === '\r') { }
    else if (c === '\n') { row.push(f); rows.push({ line: start, cells: row }); row = []; f = ''; any = false; start = ++line; }
    else { f += c; any = true; }
  }
  if (any || f !== '' || row.length) { row.push(f); rows.push({ line: start, cells: row }); }
  return rows;
}
const rows = parseCsv(csv).filter(r => !(r.cells.length === 1 && r.cells[0].trim() === ''));
const data = rows.slice(1);
const order = []; const map = new Map();
for (const r of data) {
  const sku = (r.cells[0] || '').trim().toUpperCase();
  const qs = (r.cells[1] || '').trim();
  if (!/^\d+$/.test(qs) || Number(qs) < 1) fail(`line ${r.line}: invalid qty`);
  if (!Object.prototype.hasOwnProperty.call(prices, sku)) fail(`line ${r.line}: unknown sku ${sku}`);
  if (!map.has(sku)) { map.set(sku, 0); order.push(sku); }
  map.set(sku, map.get(sku) + Number(qs));
}
if (!order.length) fail('no order lines');
const tp = { gold: 3, silver: 1, none: 0 }[tier];
const lines = order.map(sku => {
  const p = prices[sku], qty = map.get(sku);
  const gross = p.unit_price * qty;
  let pct = 0; for (const t of p.tier_discounts || []) if (t.min_qty <= qty && t.percent > pct) pct = t.percent;
  const vd = rh(gross * pct, 100);
  const td = rh((gross - vd) * tp, 100);
  const net = gross - vd - td;
  const vat = rh(net * p.vat, 100);
  return { sku, name: p.name, qty, unit_price: p.unit_price, gross, volume_discount: vd, tier_discount: td, net, vat_rate: p.vat, vat, total: net + vat };
});
const subtotal = lines.reduce((a, l) => a + l.net, 0);
const shipping = subtotal < 2000000 ? 30000 : 0;
const vat_total = lines.reduce((a, l) => a + l.vat, 0) + rh(shipping * 10, 100);
const raw = subtotal + shipping + vat_total;
const grand_total = rh(raw, 100) * 100;
process.stdout.write(JSON.stringify({ lines, subtotal, shipping, vat_total, rounding: grand_total - raw, grand_total }, null, 2) + '\n');
