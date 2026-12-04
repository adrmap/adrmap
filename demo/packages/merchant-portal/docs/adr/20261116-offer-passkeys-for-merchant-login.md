---
title: Offer passkeys for merchant login
status: proposed
date: 2026-11-16
tags: [security, frontend, compliance]
deciders: [Kenji Morimoto, Sofia Esposito, Nadia Rahimi]
---

> **Proposed.** Up for review in the security guild on 2026-12-09. Open question at the end.

## Context and Problem Statement

Portal users log in with an email address, a password and a TOTP code from an authenticator app. TOTP
has been mandatory since launch. It has not been enough:

- In October 2026 a phishing campaign imitated our login page on a look-alike domain and relayed the
  TOTP codes in real time. 14 users at 6 merchants entered their credentials. On three accounts the
  attackers logged in; on one they changed a seller's payout bank account. The change was caught by
  the 24-hour cooling-off period for bank account changes and reverted, so no money was lost
  (INC-2026-038).
- Under PSD2's strong customer authentication rules and our own risk assessment, changing a payout
  destination is a high-risk action. Our current answer to "how do you prevent real-time phishing?" is
  the cooling-off period, which merchants dislike because it delays legitimate changes.
- Support resets about 120 TOTP devices a month, the most common ticket type after refunds.

Portal usage: 3,900 active users at 410 merchants, 92 % on desktop Chrome, Edge or Safari, which all
support passkeys. About a third of users are in merchants' finance teams, who share laptops less than
one might fear but use password managers more than one might hope.

How should we make portal login resistant to phishing without making it harder to use?

## Decision Drivers

- Phishing resistance: credentials must be useless on a look-alike domain
- Lower support load, not higher
- Works for small merchants without IT departments as well as for enterprises
- A migration path; we cannot lock 3,900 users out on a deadline

## Considered Options

1. Offer passkeys (WebAuthn) to everyone, make them the default for new users, and require a passkey
   for high-risk actions
2. Require hardware security keys for all users
3. Single sign-on (SAML/OIDC) with the merchant's identity provider

## Proposed Outcome

Option **1, passkeys**, because a passkey is bound to `portal.quaybridge.example` by the browser, so it
cannot be phished on another domain, and it replaces both the password and the TOTP code with a
fingerprint, face or PIN.

```mermaid
sequenceDiagram
    autonumber
    participant U as User
    participant B as Browser / platform authenticator
    participant P as Portal auth service
    U->>B: Clicks "Sign in with a passkey"
    B->>P: POST /auth/passkey/options
    P-->>B: challenge (32 random bytes), rpId = portal.quaybridge.example
    B->>U: Touch ID / Windows Hello / PIN
    U-->>B: Verified
    B->>B: Sign challenge with the private key for this rpId
    B->>P: POST /auth/passkey/verify (credential ID, signature, authenticator data)
    P->>P: Verify signature, origin, rpId hash, user verification flag, sign count
    P-->>B: Set-Cookie: session (HttpOnly, Secure, SameSite=Strict)
```

```ts
// Portal sign-in: request an assertion for our relying party.
const options = await api.POST("/auth/passkey/options", {});
const credential = (await navigator.credentials.get({
  publicKey: {
    challenge: base64url.decode(options.data!.challenge),
    rpId: "portal.quaybridge.example",
    userVerification: "required",
    timeout: 60_000,
  },
  mediation: "conditional", // offer passkeys in the email field's autofill
})) as PublicKeyCredential | null;
```

Rollout plan, if accepted:

1. **Q1 2027.** Users can add passkeys in their profile; login offers passkeys first. Passwords and
   TOTP remain.
2. **Q2 2027.** New users sign up with a passkey. Changing payout bank accounts, creating API keys and
   inviting users with the admin role require a passkey assertion with user verification
   (step-up), even within a session.
3. **Q3 2027.** If at least 80 % of active users have a passkey, the 24-hour cooling-off period for
   bank account changes made with a passkey is removed.

### Expected consequences

- Good, because the attack in INC-2026-038 would fail: the look-alike domain cannot obtain an
  assertion for our relying party ID.
- Good, because synced passkeys (in the platform's or a password manager's keychain) survive a new
  laptop or phone, which should reduce the device reset tickets.
- Bad, because account recovery becomes the weakest link. A user who lost every passkey must recover
  through their merchant's admin plus an email confirmation; the recovery itself must not be
  phishable. Kenji drafts the recovery flow before the review (SEC-88).
- Bad, because synced passkeys live in third-party keychains. For the high-risk actions some
  enterprise merchants may want device-bound keys only; the policy is per merchant.
- Bad, because two login methods coexist for at least a year, with the support and testing load that
  brings.

### Confirmation (if accepted)

- Share of active users with a passkey, per merchant, on the security dashboard (target 80 % by end
  of Q2 2027).
- Monthly authenticator reset tickets (target: below 40).
- A red-team phishing exercise in Q2 2027 against users with passkeys.

## Pros and Cons of the Options

### Passkeys

- Good, because they are phishing-resistant, easy to use and built into every browser our users have.
- Bad, because of the recovery flow and a long transition period.

### Hardware security keys for everyone

- Good, because they are the strongest option and device-bound.
- Bad, because we would ship and replace keys for 3,900 users at 410 merchants, and a lost key on
  payout day is a support emergency.

### SSO with the merchant's identity provider

- Good, because enterprises already ask for it and it moves credential management to them.
- Bad, because small merchants have no identity provider, and SSO is only as phishing-resistant as the
  merchant's own setup. We will offer it to enterprise merchants regardless (MX-260), as a complement.

## Open question

Should the step-up for high-risk actions also apply to API key creation via the API itself, which
uses API keys rather than a browser session? Current proposal: no, but API keys with the `payouts:write`
scope can only be created from the portal.

## More Information

- Postmortem: [INC-2026-038, phishing of portal credentials](https://wiki.quaybridge.example/postmortems/inc-2026-038).
- Earlier session design: [Build the merchant portal as a React single-page app](./20250908-build-the-merchant-portal-as-a-react-spa.md).
