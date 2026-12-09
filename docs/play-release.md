# Google Play release runbook

Everything needed to take the Android build (`com.syllepsis.app`) from a signed AAB to a Play Store
release, and to get the Google Drive OAuth consent screen verified. The desktop build's Google
setup is in [sync-backup.md](sync-backup.md); the Android build itself is in [android.md](android.md).

Public pages that Google and Play link to:

- Privacy policy: https://syllepsis.org/privacy
- Terms of use: https://syllepsis.org/terms
- Support contact: colin@syllepsis.org

## Manual console steps

Do these in order. Items marked **(blocking)** must be done before the step after them can finish.

1. **Website and mail (blocking).**
   - Confirm https://syllepsis.org is live and serves `/privacy` and `/terms`. The site deploys from
     `website/` through `website.yml` on every push to `main` that touches it (see [release.md](release.md)).
   - **www redirect.** In Cloudflare DNS add a proxied `CNAME www → syllepsis.org`. Then add a
     Redirect Rule (Rules > Redirect Rules > "Redirect from WWW to root" template): hostname equals
     `www.syllepsis.org`, dynamic target `concat("https://syllepsis.org", http.request.uri.path)`,
     status 301, preserve query string. Check with `curl -sI https://www.syllepsis.org/privacy`. It
     should return a 301 to `https://syllepsis.org/privacy`.
   - **Search Console (DNS TXT).** Verify the domain in Google Search Console. Use the same Google
     account that owns the Cloud project. Add a **Domain** property (not URL-prefix) for
     `syllepsis.org`. That one property also covers `www`. Search Console shows a
     `google-site-verification=…` TXT value. Either accept its Cloudflare auto-connect, or add the
     record yourself: Cloudflare DNS > Add record > Type `TXT`, Name `@`, Content the full value.
     Check with `dig +short TXT syllepsis.org`, then press **Verify**. Leave the TXT record in place,
     because Google re-checks it.
   - **Mailbox (Cloudflare Email Routing).** The colin@syllepsis.org address is the support contact
     on the consent screen and in the store listing, so someone must read it. In Cloudflare go to
     Email > Email Routing > Get started. Add a custom address `colin` that forwards to your existing
     inbox, then confirm the verification mail Cloudflare sends there. Let Cloudflare add its MX and
     SPF records. Check with `dig +short MX syllepsis.org`, then send a test mail from an outside
     account. Routing only receives mail. To reply *as* colin@syllepsis.org, add it as a "Send mail
     as" address in your mail client through an SMTP provider. If you skip that, replies come from
     your personal address.
2. **Google Auth Platform: branding and data access.**
   - Branding: app name "Syllepsis", app logo, support email colin@syllepsis.org, home page
     https://syllepsis.org, privacy policy https://syllepsis.org/privacy, terms
     https://syllepsis.org/terms, authorized domain `syllepsis.org`.
   - App logo: a square 120×120 PNG, at most 1 MB, made from the app icon with
     `sips -z 120 120 crates/syllepsis-tauri/icons/icon.png --out syllepsis-oauth-logo-120.png`.
     Google shows it on the consent screen and on the user's myaccount.google.com/connections page.
     Until it is set and brand verification approves it, both pages show a generic icon.
     Uploading a logo triggers brand verification, so submit it together with step 5.
   - Data Access: add only `https://www.googleapis.com/auth/drive.file`. Do not add broader Drive scopes.
   - Audience: add the closed-test Google accounts as test users while the app is in testing mode.
3. **Android OAuth clients (one per signing certificate).** Create them in the same Google Cloud
   project as the desktop client, because `drive.file` grants are per project. Type: Android. Package
   name: `com.syllepsis.app`. Register one client for each SHA-1:
   - the debug keystore SHA-1 (local debug builds),
   - the upload key SHA-1 (CI-signed APKs and AABs, see step 4),
   - the Play App Signing SHA-1 (copied from Play Console after the first AAB upload, see step 4).

   Get the SHA-1 values with:

   ```sh
   keytool -list -v -keystore ~/.android/debug.keystore -alias androiddebugkey -storepass android -keypass android
   keytool -list -v -keystore ~/syllepsis-upload.jks -alias upload
   ```

   The Play App Signing SHA-1 is in Play Console under **Setup > App integrity**.
4. **GitHub `release` environment and first upload.**
   - Create the GitHub `release` environment and add the `ANDROID_*` secrets:
     `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD`.
     Keystore setup is in [android.md](android.md).
     From then on every release tag builds the signed AAB and APK into the draft release (the
     `android` job in `release.yml`, see [release.md](release.md)).
   - Create the app in Play Console, then upload the first AAB by hand to the **Internal testing** track.
   - Enroll in Play App Signing when prompted. Register the Play App Signing SHA-1 with the Android
     OAuth clients (step 3).
5. **Start the closed test and submit brand verification at the same time.**
   - Start the 14-day closed test (requirements below).
   - Submit OAuth brand verification in Google Auth Platform. Verification can run while testers
     opt in.
   - Before opening the release to everyone, move the OAuth Audience to **In production**. While the
     app is in testing mode, desktop refresh tokens expire after 7 days, which breaks long-lived
     testing.

## Play Console declarations

### Data Safety form

| Question | Answer |
|---|---|
| Data types collected | **Files and docs** (user-generated content: the user's notes and attachments) |
| Collected by the developer | **No.** The developer runs no servers and collects no data. |
| Transfers | Initiated by the user only: sync to the user's own Google Drive or Dropbox, and cloud AI calls to the provider the user configured with their own API key. Declare these as user-initiated transfers, not developer collection. |
| Data encrypted in transit | **Yes.** Built-in provider connections use HTTPS. A user-entered OpenAI-compatible server uses whatever address the user entered. |
| Can users request deletion | Yes, locally. Deleting the app or a book removes local data. Disconnecting a provider deletes tokens and revokes Google access. Synced files are deleted in the user's own cloud account. There is no developer account, so there is no account-deletion request form. |
| Google user data | Used only for Drive sync of files the app created (`drive.file`). Not used for ads, not sold, not used to train AI models, not read by humans. State the Limited Use statement exactly as in the privacy policy. |

Keep the answers aligned with https://syllepsis.org/privacy. If the privacy policy changes, update this
form too.

### Content rating questionnaire (IARC)

- No violence, sexual content, profanity, gambling, or controlled substances. Answer "no" to each.
- Users cannot interact with each other or share content with other users inside the app. Answer "no"
  to user-to-user interaction and to a shared feed. Static-site publishing is a user-run export outside
  the app, not an in-app social feature.
- The app does not show ads and does not allow purchases.

### Target audience and content

- Target age groups: **13 and older.** Do not select children's age groups.
- The app is not designed for or directed at children under 13. The privacy policy and terms say so.
- Ads: no ads.

### Developer identity and EU trader declaration

- The developer account holder is Colin Catlin. Use the same name the public LICENSE file uses.
- Contact email: colin@syllepsis.org. Website: https://syllepsis.org.
- Under **Account details** in Play Console, declare EU trader status. Syllepsis is free and not a
  commercial trade, so the usual answer is "not a trader". Confirm this for your own situation before
  submitting. The declaration is visible to EU users in the store listing.

## Closed test requirement (new personal developer accounts)

Google requires a new personal developer account to run a closed test before production access:

- At least **12 testers** must opt in, and stay opted in, for **14 consecutive days**.
- Testers join through the closed track's opt-in link. Their Google accounts also go in the Google Auth
  Platform test-user list (step 2), or Drive sign-in is blocked while the app is in testing mode.
- Track the count and the 14-day window in Play Console. If a tester leaves, the clock may reset, so
  add spares.

## Track promotion

1. **Internal testing**: first manual AAB upload and any CI-built AAB for quick checks. Up to 100 testers.
2. **Closed testing**: the 12-tester, 14-day track above. Promote the same release from Internal.
3. **Production**: after the closed-test requirement is met, apply for production access in Play
   Console, then promote the release to Production. Before this, move the OAuth Audience to **In
   production** (manual step 5).

Promote a release rather than uploading a new build to each track, so every track runs the same
signed artifact.

## versionCode policy

`versionCode` must increase on every upload, and Play rejects a lower or equal value. Use:

```
versionCode = major * 1_000_000 + minor * 10_000 + patch * 100 + rc
```

- `rc` is the release-candidate number, `1` to `98`, for pre-releases.
- Final releases use `rc = 99`. A final release therefore always sorts above its own release candidates.

Examples:

| Version | versionCode |
|---|---|
| 0.1.0-rc.1 | 10001 |
| 0.1.0-rc.2 | 10002 |
| 0.1.0 (final) | 10099 |
| 0.1.1-rc.1 | 10101 |

The formula is implemented by `scripts/android-version-code.sh`. That script is not yet committed to
the repository; add it before the first AAB upload, and have the release workflow call it rather than
computing the number by hand.

## Pre-upload checklist

- [ ] https://syllepsis.org/privacy and https://syllepsis.org/terms load.
- [ ] Android OAuth clients exist for the debug, upload, and Play App Signing SHA-1s.
- [ ] `versionCode` follows the policy above and is higher than the last upload.
- [ ] Data Safety answers match the privacy policy.
- [ ] The app launches on a device, and a Drive connect and sync works with a test-user account.
