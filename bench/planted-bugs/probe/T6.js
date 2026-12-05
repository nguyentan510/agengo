const { parseArgs } = require(process.env.D + '/src/args.js');
let bad = 0;
try { parseArgs(['o']); bad = 1; } catch (e) { if (e.exitCode !== 2) bad = 1; }
try { parseArgs(['--customer-tier=gold', 'o', 'p']).tierPercent === 3 || (bad = 1); } catch { bad = 1; }
if (bad) { console.log('FAIL T6'); process.exit(1); }
