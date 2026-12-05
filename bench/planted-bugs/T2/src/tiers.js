'use strict';
// Percent of the volume tier that applies to qty: the entry with the highest min_qty not above qty; 0 if none.
function volumePercent(tierDiscounts, qty) {
  if (!Array.isArray(tierDiscounts) || tierDiscounts.length === 0) return 0;
  const matching = tierDiscounts.filter((t) => t.min_qty <= qty);
  if (matching.length === 0) return 0;
  return matching[matching.length - 1].percent;
}
module.exports = { volumePercent };
