- **The corpus check takes a run at full marks without `rules:`.** Since decision 35, the agent
  format leaves `rules:` and `decline:` out when nothing was missed, and the corpus failed such a
  crate (thiserror) for it. A head at full marks is now its own lines and no fence.
