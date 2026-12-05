'use strict';
const { percentOf } = require('./pct.js');
const FEE = 30000, FREE_FROM = 2000000;
// lines: [{ gross, net, ... }]. Shipping is 30000 when the subtotal (sum of net) is below 2,000,000, else 0. It carries 10% VAT.
function shipping(lines) {
  const subtotal = lines.reduce((a, l) => a + l.net, 0);
  const grossTotal = lines.reduce((a, l) => a + l.gross, 0);
  const fee = grossTotal < FREE_FROM ? FEE : 0;
  return { subtotal, fee, vat: percentOf(fee, 10) };
}
module.exports = { shipping };
