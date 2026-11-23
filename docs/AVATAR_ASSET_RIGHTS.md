# Avatar asset rights

This records the unresolved commercial rights question for the original
avatar portrait. It is written so that a later reader does not mistake a
software licence for a right to redistribute an asset.

## The asset

The nano-cube avatar renderer and the original portrait are part of XELOXY.
The renderer is code and is kept as it is. The portrait is an image with its
own rights question. It has not been removed or replaced to make the question
go away, and it must not be.

## The current position

The redistribution rights for the portrait are unverified. That means the
product cannot be published commercially with the portrait until the rights
are confirmed in writing. This is a hard release blocker, separate from code
signing.

## What is not granted

- The licence of the application does not grant a right to redistribute the
  portrait.
- The licences of the Rust dependencies do not grant that right either.
- A third-party notice or a bill of materials is not a rights clearance.
- The presence of the portrait in a development build is not evidence that it
  may be shipped to customers.

## What is needed

A written statement from the rights holder that covers commercial
redistribution of the portrait inside XELOXY, including its display in
marketing material and in the installed application. The statement should
name the asset, the product and the scope of the permission. Until it exists,
the portrait stays in the development build and out of a public release.

## What was done in this release

The portrait and the renderer were left untouched. No substitute image was
introduced. The blocker is recorded in `docs/RELEASE_STATUS.md`,
`docs/FINAL_RELEASE_REPORT.md` and `docs/LICENSE_NOTE.md`, and it remains
open. The installer work did not change the avatar or the camera behaviour.

## What is not claimed

No claim is made that the rights are cleared, that the portrait is public
domain, or that a software licence covers it. The product is not declared
commercially ready while this blocker is open.
