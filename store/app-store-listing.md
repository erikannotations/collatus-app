# Collatus — Mac App Store listing

Copy these into App Store Connect → Collatus → (version) → App Information / Prepare for Submission.
Character limits are Apple's.

## First submission of 0.2.0

1. In the Apple Developer account, register the explicit macOS bundle ID `org.erikannotations.collatus`.
2. On the build Mac, use Keychain Access → Certificate Assistant → Request a Certificate From a Certificate Authority. Save a certificate signing request to disk. Use the Apple Developer portal to request Apple Distribution and Mac Installer Distribution certificates with locally generated requests. Install the resulting certificates in the login keychain and confirm each has a private key under My Certificates.
3. Create a **Mac App Store Connect** distribution profile for that bundle ID and Apple Distribution certificate. Download the profile to the project's ignored `signing/` directory.
4. In App Store Connect → Apps → New App, select macOS, Collatus, English, the registered bundle ID and an internal SKU such as `collatus-mac`. Enter version `0.2.0`.
5. From the repository run `scripts/release-mac.sh --app-store`. The first build defaults to 1. For a later upload, set `BUILD_NUMBER` to the next number. Upload `release/Collatus_0.2.0_appstore.pkg` with Transporter and select the processed build in App Store Connect.
6. Confirm that the support and privacy URLs open without signing in, complete the listing and questionnaires, add the screenshot below and submit for review.

[Apple provisioning guide](https://developer.apple.com/help/account/provisioning-profiles/create-an-app-store-provisioning-profile/) · [Create an app record](https://developer.apple.com/help/app-store-connect/create-an-app-record/add-a-new-app/) · [Upload a build](https://developer.apple.com/help/app-store-connect/manage-builds/upload-builds/)

## App Information

| Field | Value |
|---|---|
| Name (30) | Collatus |
| Subtitle (30) | Compare two versions of a text |
| Primary category | Productivity |
| Secondary category | Education |
| Content rights | Includes the public-domain 1818 and 1831 editions of Mary Shelley’s *Frankenstein*. Confirm distribution rights for the selected territories. |
| Age rating | Complete the questionnaire considering the bundled novel, including its depictions of violence. |

## Pricing and Availability

Free, all territories.

## App Privacy

- Privacy Policy URL: https://erikannotations.github.io/collatus-app/privacy.html
- Data collection: **"No, we do not collect data from this app"** → label shows *Data Not Collected*.

## Version page

**Promotional text (170)**

> Compare two versions of any text side by side, with every addition, deletion and substitution highlighted. Built for editors, textual scholars and digital humanists.

**Description (4000)**

> Collatus compares two versions of a text — two editions, a manuscript and its transcription, a draft and its revision — and shows you exactly where they differ.
>
> Open or drag in two files and Collatus lines them up side by side, word by word. Additions, deletions and substitutions are colour-coded in each text, and connector bars between the panes link each difference to its counterpart. The panes scroll together, so you never lose your place, even in a full-length novel.
>
> Minor variants such as capitalisation, punctuation, hyphenation and spacing are recognised and can be hidden, so substantive differences stand out.
>
> BUILT FOR TEXTUAL SCHOLARSHIP
> • Plain text (.txt) and XML/TEI (.xml) files
> • For TEI, compare the text alone or the full markup
> • Export TEI XML (parallel segmentation) for digital editions
> • Export a web page of the comparison to share with colleagues
> • Export a spreadsheet of every difference — a ready-made apparatus
>
> PRIVATE BY DESIGN
> Your texts never leave your computer. Collatus has no accounts, no tracking, and does not connect to the internet.
>
> Collatus is free, open-source research software released under the Apache License 2.0.

**Keywords (100)**

```
collation,textual criticism,variants,TEI,digital humanities,diff,manuscript,edition,apparatus
```

**Support URL:** https://github.com/erikannotations/collatus-app
**Marketing URL:** https://erikannotations.github.io/collatus-app/
**Copyright:** 2026 *(your legal name)*

## App Review Information

- Sign-in required: **No**
- Notes:

> Collatus works entirely offline and needs no account. Choose “Compare Frankenstein (1818 and 1831)” on the opening screen to load both bundled editions and enable all three exports. To test file import, create any two short plain-text files (e.g. in TextEdit → Format → Make Plain Text), then drag one onto each pane, or click "choose a file" in each pane. Differences are highlighted and linked by bars in the centre; the export buttons appear at the top once both files are loaded.
>
> The com.apple.security.network.client entitlement is present only because the system web view (WKWebView) used to draw the interface requires it inside the App Sandbox. Collatus itself makes no network connections.

## Screenshots

Prepared screenshot: [Frankenstein Preface, 2560 × 1600](screenshots/collatus_screenshot_2560x1600.png).

Mac screenshots must be 16:10: 1280×800, 1440×900, 2560×1600 or 2880×1800. Up to 10; the first 3 matter most.
Use **public-domain texts** (not the qntm test novel, which is copyrighted), e.g. *Frankenstein* 1818 vs 1831.

1. Full comparison view: both panes, highlights and connector bars visible.
2. A close-up with minor variants shown, then hidden (two shots, or one with the toggle visible).
3. A TEI file being opened (the "text only / full markup" choice).
4. The export buttons with a tooltip showing.
5. The exported web page open in a browser.
