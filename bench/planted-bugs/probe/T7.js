const { lineVat } = require(process.env.D + '/src/vat.js');
const r = lineVat(1235, 10);
if (r.vat !== 124 || lineVat(9007199254740, 8).vat !== 720575940379 ) { console.log('FAIL T7'); process.exit(1); }
