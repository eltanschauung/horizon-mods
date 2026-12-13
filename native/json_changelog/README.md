# JSON Changelog

The dedicated server creates `config/changelog.json` on first start. Edit the title, paragraphs and dated entries there. The entire file is public. Keep it under 128 KiB and use plain text.

The Whalecraft host runs `publisher/publish.py` every minute via the supplied systemd timer. It uses the host account's GitHub CLI access to publish the document and its SHA-256 together on the existing server-sync branch. No credentials are needed by the mod. Invalid documents leave the last published revision intact.

The launcher checks the hash at startup. It stores verified JSON in its own data directory and retains it for offline use. Editing the server file requires no new launcher release or game restart.

For a new host, replace USER_NAME in the service template with the server account and install the publisher under its ~/.local/lib/whalecraft-news directory.
