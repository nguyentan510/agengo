'use strict';
// Merge rows with the same sku: qty summed, order of first appearance. sku is trimmed and upper-cased.
function mergeRows(rows) {
  const seen = new Map();
  for (const r of rows) {
    const sku = r.sku.trim();
    const key = sku;
    if (seen.has(key)) seen.get(key).qty += r.qty;
    else seen.set(key, { sku: sku.toUpperCase(), qty: r.qty });
  }
  return [...seen.values()];
}
module.exports = { mergeRows };
