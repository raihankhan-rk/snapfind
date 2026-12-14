# Homebrew formula for snapfind.
#
# This file is the template for raihankhan-rk/homebrew-tap (Formula/snapfind.rb).
# It builds from the tagged source tarball, the same way homebrew-core
# formulae do, so users never run a binary Homebrew did not build itself.
# `scripts/homebrew-formula.sh <version>` fills in the url and sha256.
class Snapfind < Formula
  desc "Blazing-fast, smarter file search for macOS, built on Spotlight"
  homepage "https://github.com/raihankhan-rk/snapfind"
  url "https://github.com/raihankhan-rk/snapfind/archive/refs/tags/v0.1.0.tar.gz"
  sha256 "0000000000000000000000000000000000000000000000000000000000000000"
  license any_of: ["MIT", "Apache-2.0"]
  head "https://github.com/raihankhan-rk/snapfind.git", branch: "main"

  depends_on "rust" => :build
  depends_on :macos

  def install
    system "cargo", "install", *std_cargo_args
  end

  test do
    assert_match "snapfind #{version}", shell_output("#{bin}/snapfind --version")
    assert_match "nothing to search for", shell_output("#{bin}/snapfind 2>&1", 2)
  end
end
