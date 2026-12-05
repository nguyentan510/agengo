const { parseOrderRows } = require(process.env.D + '/src/orders.js');
const r = parseOrderRows('sku,qty\n\nA1,x\n');
if (r[0].line !== 3) { console.log('FAIL T3 blank line counted, got ' + r[0].line); process.exit(1); }
