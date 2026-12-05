const { roundHalfUp, percentOf } = require(process.env.D + '/src/round.js');
if (percentOf(30000000000, 10) !== 3000000000) { console.log('FAIL T1 large amount'); process.exit(1); }
