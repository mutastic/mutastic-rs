- **A workspace with a Swift package in it builds in the copy.** mutastic copied a SwiftPM
  package's `.build` directory into its copy of the workspace, and Swift's module cache, which
  holds the absolute paths it was built at, refused the copy's, so the baseline failed until the
  `.build` directories were deleted. A `.build` beside a `Package.swift` is now left out of the
  copy, and Swift builds there afresh; any other `.build` is still copied.
