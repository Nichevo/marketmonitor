# Privacy and security

This repository is public. It holds code only.

## Never commit

- Anyone's name, email address or other personal details (the owner's, partners', family's).
- Holdings, amounts, account numbers, balances, or anything copied from a personal spreadsheet.
- A personal watchlist. Watchlists live only in the local database on the PC.
- API keys, tokens, spreadsheet IDs, OAuth client IDs, private domains or hostnames.
- Database files (`*.db`), exports or logs from a real install.

Tests, fixtures and the browser demo use made-up data only (symbols like `SAMPLE`, `DEMO1`).

## Commits and pull requests

- Commit as the GitHub username with the GitHub noreply email.
- PR descriptions credit the GitHub username only. No "Requested by <name>" line.
- Before pushing run `sh scripts/check-private.sh --all`. It reads a blocklist of words kept
  outside the repo at `~/.config/marketmonitor/blocklist.txt`.

## What the app sends

Only ticker symbols and search words go to Yahoo Finance, with a generic browser
User-Agent. The unit prices of a Simplicity fund come from its own website, by the name of the fund.
The calendar feeds (ForexFactory, interest.co.nz, Nager.Date) and the futures positions (CFTC) are
fetched without any personal input. Holdings pasted into My shares are kept only in the local database: prices are asked for by
ticker, and units, costs and values are never sent. Price alerts not seen yet are written to a file
on this PC for Window Dock (ticker, price and any note typed with the level), with the prices chosen
to show there, their last 5 trading days and short views of the watchlists, price levels, coming dates and markets. Other programs on
this PC can read that file, so units, costs and values are never in it. Another program on this PC can leave a list of tickers in a folder and finds their
prices beside it: only tickers, and from which day on prices are needed, are read from the list. The
tickers go to Yahoo Finance like the others, and the days stay here. The page of market moves for a newsletter reader, off until
switched on in Settings, is a file on this PC too: it is made from markets and the members of indexes only, never from holdings,
watchlists, price levels or alerts. The reader may pass it on, so nothing personal may ever go in. Nothing about the person or
their holdings leaves the PC. To see whether there is a new version, the app reads this repository's
public list of releases. Newsdesk is only called on this PC or the local network (other addresses
are refused); later integrations (worldmodel, a local model) do the same.
