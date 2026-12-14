# Homebrew cask for SnapFind.app (Finder integration + the snapfind CLI).
#
# This file is the template for raihankhan-rk/homebrew-tap (Casks/snapfind.rb).
# `scripts/homebrew-cask.sh <version>` fills in the version and sha256.
# The app must be signed with a Developer ID and notarized (release.yml does
# this when the signing secrets are set); Homebrew rejects casks that fail
# Gatekeeper.
cask "snapfind" do
  version "0.1.0"
  sha256 "0000000000000000000000000000000000000000000000000000000000000000"

  url "https://github.com/raihankhan-rk/snapfind/releases/download/v#{version}/SnapFind-v#{version}.zip"
  name "SnapFind"
  desc "Blazing-fast, smarter file search for Finder, built on Spotlight"
  homepage "https://github.com/raihankhan-rk/snapfind"

  depends_on macos: ">= :big_sur"
  conflicts_with formula: "snapfind"

  app "SnapFind.app"
  binary "#{appdir}/SnapFind.app/Contents/Helpers/snapfind"

  # Switch on the Finder extension and the ⇧⌘Space shortcut (menu bar icon,
  # opens at login). Finder's search-scope setting is NOT changed; see caveats.
  postflight do
    system_command "#{appdir}/SnapFind.app/Contents/Helpers/snapfind",
                   args: ["finder", "install", "--no-tune"]
  end

  uninstall_preflight do
    system_command "#{appdir}/SnapFind.app/Contents/Helpers/snapfind",
                   args:         ["finder", "uninstall"],
                   must_succeed: false
  end

  uninstall quit: "io.github.raihankhan-rk.snapfind"

  caveats <<~EOS
    SnapFind is now in Finder:
      - press ⇧⌘Space in any Finder window (change it from the menu bar icon)
      - or right-click inside any folder → "Search Here with SnapFind"
      - toolbar button: View → Customize Toolbar…, drag in "SnapFind"

    To also make Finder's own search box search the current folder by
    default (much faster), run:
      snapfind tune --apply
  EOS
end
