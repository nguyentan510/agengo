'use strict';
const TIERS = { gold: 3, silver: 1, none: 0 };
const USAGE = 'usage: invoice ORDERS.csv PRICES.json [--customer-tier gold|silver|none]';
class CliError extends Error { constructor(message, exitCode) { super(message); this.exitCode = exitCode; } }
// Parse arguments after the script name. Option errors exit 1, a wrong number of positionals exits 2.
function parseArgs(argv) {
  let tier = 'none';
  const positional = [];
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--customer-tier') {
      if (i + 1 >= argv.length) throw new CliError('--customer-tier requires a value', 1);
      tier = argv[++i];
    } else if (a.startsWith('--customer-tier=')) {
      tier = a.slice('--customer-tier='.length);
    } else if (a.startsWith('-')) {
      throw new CliError(`unknown option: ${a}`, 1);
    } else positional.push(a);
  }
  if (!Object.prototype.hasOwnProperty.call(TIERS, tier)) throw new CliError(`invalid --customer-tier: ${tier}`, 1);
  if (positional.length !== 2) throw new CliError(USAGE, 2);
  return { orders: positional[0], prices: positional[1], tier, tierPercent: TIERS[tier] };
}
module.exports = { parseArgs, CliError };
