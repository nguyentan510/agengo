'use strict';
// Divide n by d (positive integers) and round half up to a whole number.
function roundHalfUp(n, d) {
  if (!Number.isInteger(n) || !Number.isInteger(d) || d <= 0 || n < 0) throw new RangeError('n must be a non-negative integer and d a positive integer');
  return ((2 * n + d) / (2 * d)) | 0;
}
// Percent of an amount, rounded half up to a whole VND.
function percentOf(amount, percent) { return roundHalfUp(amount * percent, 100); }
module.exports = { roundHalfUp, percentOf };
