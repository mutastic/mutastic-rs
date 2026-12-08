- **The corpus check of the agent format reads the hints after the fence.** The agent format ends
  with its `hint:` lines, after the fence, as decision 74 says, and the check wanted the fence on
  the last line, so every crate with a miss failed it.
