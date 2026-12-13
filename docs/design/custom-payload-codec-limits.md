# Custom payload discard limits

Part of the raw payload transport work tracked by arismoko/horizon#2882. This change is only the
existing codec boundary, not a new registration or negotiation mechanism.

## Vanilla contract

In Minecraft 26.3, `ServerboundCustomPayloadPacket.MAX_PAYLOAD_SIZE` is 32,767 and
`ClientboundCustomPayloadPacket.MAX_PAYLOAD_SIZE` is 1,048,576. Both configuration
and play pass these values to `DiscardedPayload.codec` for an **unknown id**.
That codec checks the remaining body length before consuming it. The identifier
is not included in the limit. A body exactly at the limit passes; one byte over
fails the session. These are not caps on registered payloads.

The constants were checked against the pinned vanilla classfiles with `javap
-constants -private`, the decompiled packet classes, and REA inspection of the
packet classes and `DiscardedPayload.codec`. No third-party implementation code
is included here.

Registered payloads follow their own codec constraints. Only the connection
knows whether framing and compression apply. The [raw transport](raw-custom-payload-transport.md#limits-are-codec--and-connection-aware)
therefore owns frame limits and named send errors before writing. Packet
splitting is out of scope.

## Boundary

The [engine channel matrix](../../crates/horizon-protocol/src/packets/custom_payload.rs)
and [frozen connection registry](../../crates/horizon-protocol/src/packets/custom_payload/registry.rs)
match the exact id, phase and receiving direction. All other combinations
use the discard fallback. No namespace is exempt. A local codec alone
does not authorize a send to a peer. At the codec-only stage, quiet-command
and legacy mod-message advertisements had empty clientbound configuration
bodies. The raw transport later replaced the mod-message envelope.

Existing codec constraints remain with their owners:

| Channel | Existing owner and constraints |
| --- | --- |
| `minecraft:brand` | UTF string codec, 32,767 UTF-16 code units, not 32,767 bytes |
| `horizon:quiet_commands` | `quiet`, 32,767 body bytes, 256 lines with 256 characters each |
| `horizon:recipe_book_settings` (configuration) | exact private capability version byte `[1]` |
| `horizon:mod_list` | `mod_list`, 128 entries, 64-character id and version fields on decode |
| `horizon:attachment_sync` | `attachment_sync`, 1,048,576 body bytes |
| `horizon:menu_extra` | `menu_extra`, 32,768 extra-data bytes plus window/position/framing |
| `horizon:anvil_cost` | `anvil_cost`, one VarInt window and one fixed i32 cost, no trailing bytes |
| `horizon:lod` | `lod_net`, fixed offer/request fields; replies at most 524,288 bytes |
| `horizon:block_registry` | `content_identity`, an empty digest query or exactly 32 digest bytes |
| `horizon:recipe_content` | `lan::recipes`, content parts at most 1,047,552 bytes |
| `horizon:recipe_transfer` | `lan::recipes`, request has a VarInt window, a 512-character recipe id and at most one flag byte; reply is empty or a VarInt window and one result byte; no trailing bytes |
| `horizon:recipe_book_settings` | `recipe_book::settings_codec`, 524,288 body bytes |
| `horizon:levels` | `viewed_levels`, configuration both ways: exactly a 2-byte query and a 3-byte answer for a served revision (1 to 3), while another revision's bytes after its revision are ignored; play clientbound only: one level's packets, each of a level-scoped kind (from revision 3 also `Sound` and `SoundEntity`, a protocol error below it) and read exactly by its play codec; a serverbound play payload is refused |

Check unknown bodies before copying them. The old LAN checks copied first
and incorrectly capped known ids. Keep the id, size and limit in
`PayloadTooLarge` so raw sends can report the error without reparsing.

[Decoder regressions](../../crates/horizon-client/src/lan/payload_bounds_tests.rs)
exercise oversized bodies. Fixed shapes must reject trailing bytes. Bound
variable fields before allocation, even inside a valid network frame.
The original fix also aligned recipe-content receive and send limits,
checked digest shape, rejected trailing LOD offer bytes and validated
brand strings before copying.

## Checked encoding

All mod-controlled sends, including configuration and LOD, must use the
[checked packet encoders](../../crates/horizon-protocol/src/packets/mod.rs)
before allocating the encoded body. Trusted `encode` stays infallible and
must never truncate. Making every gameplay producer return `Result` would
force an unrelated API migration. Receivers enforce discard limits independently.
