'use strict';
// Round n/d half up for non-negative integers, exact (BigInt), result as a Number.
function divRoundHalfUp(n, d) { const N = BigInt(n), D = BigInt(d); return Number((2n * N + D) / (2n * D)); }
// Price one invoice line: net amount after discounts, vat percent of net rounded half up, total = net + vat.
function lineVat(net, vatPercent) {
  if (!Number.isSafeInteger(net) || net < 0) throw new RangeError('net must be a non-negative safe integer');
  const vat = divRoundHalfUp(BigInt(net) * BigInt(vatPercent), 100);
  return { net, vat, total: net + vat };
}
module.exports = { lineVat, divRoundHalfUp };
