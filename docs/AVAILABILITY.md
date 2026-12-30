# Pause an instance and limit casual photo saving

## Pause and resume

The host header has a **Tạm dừng chat** button. After confirmation, it pauses the chat application across all rooms. The same control becomes **Bật lại chat** for the host to resume it.

The Rust server stores a global paused flag in the encrypted catalog. The gate runs before child-room routing. While paused, guests cannot read room state, send messages, redeem invitations, or request media. Host chat sends and new invitations/room creation are blocked too. Existing pinned hosts can still use their management access and resume the instance. Only a valid host session may change this state, using a same-origin POST. An owner link alone cannot bypass the pinned-session policy.

Guest polling receives HTTP 503 with code instance_offline. The updated client clears its displayed conversation, draft, image object URLs, and in-memory room-key cache and returns to the entry screen. An active tab normally notices on the next 3-second poll; background throttling or network conditions can delay it. Already delivered or in-flight bytes cannot be recalled.

The flag survives restart, Reset, and Destroy. Pause does not erase messages, browser keys, sessions, or guest grants. Their original expiration times continue to apply. After resume, a guest with a still-valid session can reload or use **Kiểm tra lại**. Lost host cookies/keys are not recovered by this feature.

This is an application pause, not a VPS shutdown, deletion of the Git repository, or removal of a Cloudflare Worker. Static assets and the host recovery path remain reachable. It does not hide the deployment or remove provider logs, backups, recipient copies, or screenshots. To stop the infrastructure itself, its operator must use the provider's controls or stop the native service; resuming then requires that external control channel.

## Photo saving

There is no download button. Photo elements reject the context menu and drag-start gesture, and CSS discourages touch callouts and selection where the browser supports those controls.

This only limits casual UI actions. A recipient's browser must receive the image to display it, so the application cannot guarantee prevention of downloads, developer-tool extraction, screen capture, or photographing the screen. It is not DRM or a data-loss-prevention control. Normal media authorization, E2EE, and size limits still apply.

## Validation

Three additional Rust tests cover host-only control, blocking root/child state and media plus invitation redemption, safe resume, and preservation of the flag across serialization/reset/destroy. Real-browser checks cover paused guest cleanup, rejection of guest resume, restart persistence, host recovery without key loss, and photo gesture prevention. Only disposable local stores are used.
