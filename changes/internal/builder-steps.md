- **A build tool of one step names its rounds as one of two does.** The core's `progress::Builder`
  takes its build's steps as a slice, one or more, so the Swift edition's single `build` step needn't
  be given twice, and `built` names any rounds that took the steps in their order. Nothing mutastic
  prints changes.
