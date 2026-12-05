const { volumePercent } = require(process.env.D + '/src/tiers.js');
if (volumePercent([{ min_qty: 50, percent: 10 }, { min_qty: 10, percent: 5 }], 60) !== 10) { console.log('FAIL T2 unsorted tiers'); process.exit(1); }
