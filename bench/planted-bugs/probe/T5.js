const { shipping } = require(process.env.D + '/src/shipping.js');
const r = shipping([{ gross: 2100000, net: 1990000 }]);
if (r.fee !== 30000) { console.log('FAIL T5 threshold on net'); process.exit(1); }
