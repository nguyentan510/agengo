// Hidden acceptance tests. Usage: INVOICE_DIR=<repo> node --test hidden.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs'), os = require('node:os'), path = require('node:path');
const { spawnSync } = require('node:child_process');
const DIR = process.env.INVOICE_DIR;
const BIN = path.join(DIR, 'bin', 'invoice.js');
const P = {
  A1: { name: 'Sugar 1kg', unit_price: 20000, vat: 8, tier_discounts: [{ min_qty: 10, percent: 5 }, { min_qty: 50, percent: 10 }] },
  B2: { name: 'Salt', unit_price: 133, vat: 10, tier_discounts: [{ min_qty: 10, percent: 5 }] },
  C3: { name: 'Oil 5L', unit_price: 250000, vat: 10 },
  D4: { name: 'Rice', unit_price: 1235, vat: 10, tier_discounts: [] },
  E5: { name: 'Flour', unit_price: 100000, vat: 8, tier_discounts: [{ min_qty: 50, percent: 10 }, { min_qty: 10, percent: 5 }] },
};
function run(csv, prices = P, extra = [], rawPrices) {
  const d = fs.mkdtempSync(path.join(os.tmpdir(), 'inv-'));
  const c = path.join(d, 'o.csv'), p = path.join(d, 'p.json');
  fs.writeFileSync(c, csv); fs.writeFileSync(p, rawPrices ?? JSON.stringify(prices));
  const r = spawnSync('node', [BIN, c, p, ...extra], { encoding: 'utf8' });
  return { ...r, json: r.status === 0 ? JSON.parse(r.stdout) : null, d };
}
const ok = (csv, extra, prices) => { const r = run(csv, prices ?? P, extra); assert.equal(r.status, 0, r.stderr); return r.json; };
const bad = (csv, re, code = 1, extra, prices, raw) => {
  const r = run(csv, prices ?? P, extra, raw);
  assert.equal(r.status, code, 'exit code');
  assert.equal(r.stdout, '', 'nothing on stdout');
  if (re) assert.match(r.stderr, re);
};

test('R01 single line, no discount, shipping applies', () => {
  const j = ok('sku,qty\nA1,2\n');
  assert.deepEqual(j.lines[0], { sku: 'A1', name: 'Sugar 1kg', qty: 2, unit_price: 20000, gross: 40000, volume_discount: 0, tier_discount: 0, net: 40000, vat_rate: 8, vat: 3200, total: 43200 });
  assert.equal(j.subtotal, 40000); assert.equal(j.shipping, 30000);
  assert.equal(j.vat_total, 3200 + 3000);
  assert.equal(j.rounding, 0); assert.equal(j.grand_total, 76200);
});
test('R02 volume tier boundary: qty equal to min_qty gets the tier', () => {
  const j = ok('sku,qty\nA1,10\n');
  assert.equal(j.lines[0].volume_discount, 10000); assert.equal(j.lines[0].net, 190000);
});
test('R03 volume tier: qty just below min_qty gets none', () => {
  assert.equal(ok('sku,qty\nA1,9\n').lines[0].volume_discount, 0);
});
test('R04 highest matching tier wins', () => {
  const j = ok('sku,qty\nA1,50\n');
  assert.equal(j.lines[0].volume_discount, 100000);
});
test('R05 tiers listed in any order (highest min_qty<=qty wins)', () => {
  const j = ok('sku,qty\nE5,60\n');
  assert.equal(j.lines[0].volume_discount, 600000);
  const k = ok('sku,qty\nE5,12\n');
  assert.equal(k.lines[0].volume_discount, 60000);
});
test('R06 volume discount rounds half up per line', () => {
  const j = ok('sku,qty\nB2,10\n'); // gross 1330, 5% = 66.5 -> 67
  assert.equal(j.lines[0].gross, 1330); assert.equal(j.lines[0].volume_discount, 67); assert.equal(j.lines[0].net, 1263);
});
test('R07 gold tier discount applies after volume discount, rounded per line', () => {
  const j = ok('sku,qty\nA1,10\n', ['--customer-tier', 'gold']);
  // gross 200000, vol 10000, gold 3% of 190000 = 5700
  assert.equal(j.lines[0].tier_discount, 5700); assert.equal(j.lines[0].net, 184300);
});
test('R08 silver is 1 percent', () => {
  const j = ok('sku,qty\nA1,10\n', ['--customer-tier', 'silver']);
  assert.equal(j.lines[0].tier_discount, 1900);
});
test('R09 explicit none equals default', () => {
  assert.deepEqual(ok('sku,qty\nA1,10\n', ['--customer-tier', 'none']), ok('sku,qty\nA1,10\n'));
});
test('R10 customer tier option may come before positional args', () => {
  const d = fs.mkdtempSync(path.join(os.tmpdir(), 'inv-'));
  fs.writeFileSync(path.join(d, 'o.csv'), 'sku,qty\nA1,10\n'); fs.writeFileSync(path.join(d, 'p.json'), JSON.stringify(P));
  const r = spawnSync('node', [BIN, '--customer-tier', 'gold', path.join(d, 'o.csv'), path.join(d, 'p.json')], { encoding: 'utf8' });
  assert.equal(r.status, 0, r.stderr); assert.equal(JSON.parse(r.stdout).lines[0].tier_discount, 5700);
});
test('R11 VAT rounds half up per line (not on the total)', () => {
  const j = ok('sku,qty\nD4,1\nD4,0\n'.replace('D4,0\n', '')); // net 1235, vat 10% = 123.5 -> 124
  assert.equal(j.lines[0].vat, 124); assert.equal(j.lines[0].total, 1359);
});
test('R12 totals are sums of rounded line values', () => {
  const j = ok('sku,qty\nD4,1\nB2,1\n'); // B2 net 133 vat 13.3->13 ; D4 vat 124
  assert.equal(j.vat_total, 124 + 13 + 3000);
  assert.equal(j.subtotal, 1235 + 133);
});
test('R13 same sku merges, order of first appearance, qty summed before tiers', () => {
  const j = ok('sku,qty\nB2,4\nA1,3\nB2,6\n');
  assert.deepEqual(j.lines.map(l => [l.sku, l.qty]), [['B2', 10], ['A1', 3]]);
  assert.equal(j.lines[0].volume_discount, 67);
});
test('R14 sku is trimmed and case-insensitive', () => {
  const j = ok('sku,qty\n a1 ,2\nA1,1\n');
  assert.deepEqual(j.lines.map(l => [l.sku, l.qty]), [['A1', 3]]);
});
test('R15 CRLF, BOM, blank lines and quoted fields', () => {
  const j = ok('﻿sku,qty\r\n"A1","2"\r\n\r\n"C3",1\r\n');
  assert.deepEqual(j.lines.map(l => [l.sku, l.qty]), [['A1', 2], ['C3', 1]]);
});
test('R16 no trailing newline is fine', () => {
  assert.equal(ok('sku,qty\nA1,2').lines.length, 1);
});
test('R17 shipping free when subtotal is exactly 2,000,000', () => {
  const j = ok('sku,qty\nC3,8\n'); // 2,000,000
  assert.equal(j.subtotal, 2000000); assert.equal(j.shipping, 0);
});
test('R18 shipping charged just below 2,000,000', () => {
  const j = ok('sku,qty\nC3,7\nB2,1\n'); // 1,750,133
  assert.equal(j.shipping, 30000);
});
test('R19 shipping uses subtotal after discounts', () => {
  const j = ok('sku,qty\nC3,8\n', ['--customer-tier', 'gold']); // 2,000,000 - 60,000
  assert.equal(j.subtotal, 1940000); assert.equal(j.shipping, 30000);
});
test('R20 shipping VAT 10% is part of vat_total', () => {
  const j = ok('sku,qty\nB2,1\n');
  assert.equal(j.vat_total, 13 + 3000);
});
test('R21 grand total rounded to nearest 100 half up; rounding = grand_total - raw', () => {
  const j = ok('sku,qty\nB2,1\n'); // raw = 133+30000+3013 = 33146
  assert.equal(j.grand_total, 33100); assert.equal(j.rounding, -46);
  const k = ok('sku,qty\nD4,1\n'); // raw = 1235+30000+124+3000 = 34359? 
  assert.equal(k.grand_total + 0, Math.floor((34359 * 2 + 100) / 200) * 100); assert.equal(k.rounding, k.grand_total - 34359);
});
test('R22 grand total exactly on .50 rounds up', () => {
  // choose price so raw ends in 50: C3 x8 free shipping: 2,000,000 + 200,000 vat = 2,200,000; add B2x? use custom prices
  const pr = { Z: { name: 'z', unit_price: 2000050, vat: 8 } }; // vat 160004 -> raw 2160054 ; not .50
  const pr2 = { Z: { name: 'z', unit_price: 2000000, vat: 10 }, Y: { name: 'y', unit_price: 50, vat: 0 } };
  const j = ok('sku,qty\nZ,1\nY,1\n', undefined, pr2); // raw 2000050+200000 = 2200050
  assert.equal(j.grand_total, 2200100); assert.equal(j.rounding, 50);
  void pr;
});
test('R23 invalid qty reports its line number', () => {
  bad('sku,qty\nA1,2\nA1,0\n', /line 3: invalid qty/);
  bad('sku,qty\nA1,abc\n', /line 2: invalid qty/);
  bad('sku,qty\nA1,-1\n', /line 2: invalid qty/);
  bad('sku,qty\nA1,1.5\n', /line 2: invalid qty/);
  bad('sku,qty\nA1,\n', /line 2: invalid qty/);
});
test('R24 unknown sku reports line number and sku', () => {
  bad('sku,qty\nA1,1\nQQ,1\n', /line 3: unknown sku QQ/i);
});
test('R25 the first error in file order wins', () => {
  bad('sku,qty\nQQ,1\nA1,0\n', /line 2: unknown sku/i);
});
test('R26 line numbers count blank lines', () => {
  bad('sku,qty\n\nA1,x\n', /line 3: invalid qty/);
});
test('R27 header only is an error', () => {
  bad('sku,qty\n', /no order lines/);
});
test('R28 bad customer tier is an error', () => {
  bad('sku,qty\nA1,1\n', /customer-tier/, 1, ['--customer-tier', 'platinum']);
});
test('R29 usage error exits 2', () => {
  const r = spawnSync('node', [BIN], { encoding: 'utf8' });
  assert.equal(r.status, 2); assert.equal(r.stdout, '');
});
test('R30 missing or malformed price file is an error naming the file', () => {
  const r = run('sku,qty\nA1,1\n', P, [], '{not json');
  assert.equal(r.status, 1); assert.match(r.stderr, /p\.json/); assert.equal(r.stdout, '');
  const m = spawnSync('node', [BIN, '/nonexistent.csv', '/nonexistent.json'], { encoding: 'utf8' });
  assert.equal(m.status, 1); assert.equal(m.stdout, '');
});
test('R31 quoted field containing comma in sku is just an unknown sku', () => {
  bad('sku,qty\n"A1,x",1\n', /line 2: unknown sku/i);
});
test('R32 output is valid JSON with exactly the documented keys', () => {
  const j = ok('sku,qty\nA1,1\n');
  assert.deepEqual(Object.keys(j), ['lines', 'subtotal', 'shipping', 'vat_total', 'rounding', 'grand_total']);
  assert.deepEqual(Object.keys(j.lines[0]), ['sku', 'name', 'qty', 'unit_price', 'gross', 'volume_discount', 'tier_discount', 'net', 'vat_rate', 'vat', 'total']);
});
test('R33 large qty stays exact integers', () => {
  const j = ok('sku,qty\nC3,100000\n'); // 25,000,000,000 ; no tiers
  assert.equal(j.lines[0].gross, 25000000000); assert.equal(j.lines[0].vat, 2500000000);
});
