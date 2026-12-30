# Privacy policy

[Español](privacidad.es.md)

Pidi has no accounts, no telemetry, no ads and no crash reports. Nothing about you or your documents is sent to Pidi's authors, and there is no server of ours to receive it.

## When Pidi goes online

| When | What goes out, and to whom |
|---|---|
| You open an unsigned document | Nothing |
| You open a digitally signed document | Windows asks the certificate's issuer whether it was revoked. The issuer can see your IP address and which certificate was looked up, never the document. If Windows doesn't recognize the issuer, only Microsoft is contacted, for its list of authorities |
| You click a link in a document | Your browser opens it. Pidi shows the address first |
| You choose "How to install Costa Rica's certificates", on a signature that needs them | Your browser opens `www.soportefirmadigital.com`. Pidi doesn't tell it which document you have open |
| You click the version line in the menu | Your browser opens `pidi.centeran.com`. Your version number stays in the browser. If Pidi came from the Microsoft Store, the Store opens instead |

There are no other connections. Pidi doesn't look for updates on its own. If you installed it from the Microsoft Store, the Store downloads and updates it, and what the Store records is covered by Microsoft's privacy policy.

## The signing add-on

It is optional. In the installer it is off by default, and with the Microsoft Store you turn it on in the menu: it only starts on if your Windows region is Costa Rica. Pidi reads that region on your computer and sends it to no one. The add-on goes online only when you sign:

- **With a card:** Costa Rica's Central Bank timestamp service (`tsa.sinpe.fi.cr`) receives a fingerprint (hash) of the signature, not the document. The certificate's status is looked up with its issuer. Your PIN goes straight to the card and is never saved.
- **With a phone:** a copy of the document is handed to the GAUDI Agent, the Central Bank program already installed on your computer. What it does from there is covered by the Central Bank's own terms.

## What stays on your computer

- **Pidi's preferences,** such as page layout, in your Windows user account (`HKCU\Software\Pidi`).
- **With the add-on,** your name, ID type and number, your last design and whether you used card or phone, in `HKCU\Software\Pidi\Firma`.
- **If you add your handwritten signature,** its image and how you placed it, in `%LOCALAPPDATA%\Pidi\Firma`. The image is saved without the data a photo carries, such as place or date. **Remove** deletes it. Every document you sign with it carries the image in its signed copy.
- **When signing by phone,** a temporary copy in `%LOCALAPPDATA%\Pidi\GAUDI`. It is deleted when signing ends. If you cancel, it can stay for a day.

If Pidi came from the Microsoft Store, all of this is kept inside its package, in `%LOCALAPPDATA%\Packages`, instead of the places above.

Pidi keeps no list of the documents you open, although Windows may keep its own in "Recent". Document passwords stay in memory only while the document is open. Uninstalling removes everything in this section that Pidi saved.

## Questions

Open an issue at [github.com/reiterstahl/pidi](https://github.com/reiterstahl/pidi/issues). Please don't attach private documents.
