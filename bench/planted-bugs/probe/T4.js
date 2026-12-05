const { mergeRows } = require(process.env.D + '/src/merge.js');
const r = mergeRows([{ sku: 'a1', qty: 1 }, { sku: 'A1', qty: 2 }]);
if (r.length !== 1 || r[0].qty !== 3) { console.log('FAIL T4 case-insensitive merge'); process.exit(1); }
