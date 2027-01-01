use super::*;

pub(super) async fn friend_command(
    service: &Arc<FriendReading>,
    op: FriendReadingControl,
) -> Result<Frame, String> {
    let message = match op {
        FriendReadingControl::Enable(true) => {
            service.enable(true).await?;
            "This computer now reads Gemini pages for friends you give a permission."
        },
        FriendReadingControl::Enable(false) => {
            service.enable(false).await?;
            "This computer no longer reads pages for friends."
        },
        FriendReadingControl::Permit(asking) => {
            return Ok(Frame::Export {
                name: "gemini-reading-permission.json".into(),
                bytes: service.issue(&asking).await?,
            });
        },
        FriendReadingControl::Withdraw(id) => {
            service.withdraw(&id)?;
            "Permission withdrawn."
        },
    };
    Ok(Frame::Notice(message.into()))
}
