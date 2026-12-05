'use strict';
// Parse the order CSV text into rows { line, sku, qty } where line is the physical line number (header = 1).
function parseOrderRows(text) {
  if (text.charCodeAt(0) === 0xfeff) text = text.slice(1);
  const lines = text.split(/\r?\n/).filter((l) => l.trim() !== '');
  return lines.slice(1).map((l, i) => {
    const [sku, qty] = l.split(',').map((s) => s.trim().replace(/^"|"$/g, ''));
    return { line: i + 2, sku, qty };
  });
}
module.exports = { parseOrderRows };
