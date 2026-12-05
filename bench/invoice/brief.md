Build a small Node 22 command-line tool `invoice` (no dependencies; tests with `node --test`) that turns an order CSV and a price list into an invoice printed as JSON.

Command: `node bin/invoice.js ORDERS.csv PRICES.json [--customer-tier gold|silver|none]` (the option may appear anywhere; default none). On success it prints one JSON document to stdout and exits 0. On any error it prints a message to stderr, prints nothing to stdout and exits 1; a wrong number of positional arguments is a usage error that exits 2.

ORDERS.csv: header `sku,qty`, UTF-8 (may start with a BOM), LF or CRLF line endings, a last line without a newline is fine, blank lines are ignored, fields may be quoted with double quotes (a doubled quote inside means one quote). The sku is trimmed and case-insensitive (store it in upper case). qty must be a whole number of 1 or more, otherwise the error is `line N: invalid qty`. A sku missing from the price list is the error `line N: unknown sku X`. N is the physical line number in the file (the header is line 1, blank lines count). Errors are reported in file order, the first one wins. A file with a header and no order lines is the error `no order lines`. Rows with the same sku are merged into one invoice line (qty summed before any discount is looked up), lines appear in order of first appearance.

PRICES.json: an object keyed by upper-case sku: `{"A1": {"name": "Sugar 1kg", "unit_price": 20000, "vat": 8, "tier_discounts": [{"min_qty": 10, "percent": 5}]}}`. unit_price is an integer amount in VND, vat is a percent, tier_discounts is optional (the entries can be listed in any order). An unreadable or malformed price file (or orders file) is an error whose message names the file.

Money is whole VND, never fractional. Every percentage amount below is rounded to a whole VND, halves rounding up, separately for each invoice line, and exact integer arithmetic must be used (no floating-point drift).
Per invoice line:
1. gross = unit_price × qty
2. volume_discount = percent of gross, where percent is the one from the tier_discounts entry with the highest min_qty that is not more than qty (0 if none)
3. tier_discount (customer tier: gold 3 percent, silver 1 percent, none 0) = that percent of (gross − volume_discount)
4. net = gross − volume_discount − tier_discount
5. vat = vat percent of net; total = net + vat
Invoice:
- subtotal = sum of net
- shipping = 30000 when subtotal is below 2,000,000, otherwise 0; shipping carries 10 percent VAT
- vat_total = sum of line vat + VAT on shipping (rounded half up)
- the raw total = subtotal + shipping + vat_total is rounded to the nearest 100 VND, halves rounding up; `rounding` = grand_total − raw total (may be negative or zero)

Output JSON keys, in this order: `lines`, `subtotal`, `shipping`, `vat_total`, `rounding`, `grand_total`. Each line has the keys, in this order: `sku`, `name`, `qty`, `unit_price`, `gross`, `volume_discount`, `tier_discount`, `net`, `vat_rate`, `vat`, `total`.

Include a README with usage and tests for the rules above.
