class YtCli < Formula
  desc "Terminal-based YouTube browser with thumbnails and multi-player support"
  homepage "https://github.com/landonpoch/yt-cli"
  # Update this URL and sha256 when publishing a release
  url "https://github.com/landonpoch/yt-cli/archive/refs/tags/v0.1.0.tar.gz"
  sha256 "REPLACE_WITH_ACTUAL_SHA256"
  license "MIT"

  depends_on "rust" => :build
  depends_on "yt-dlp"

  def install
    system "cargo", "install", *std_cargo_args
  end

  def caveats
    <<~EOS
      yt-cli requires at least one video player. Install one or more:
        brew install mpv        # Recommended GUI player
        brew install tplay      # Terminal-based ASCII player
        brew install vlc        # Alternative GUI player

      Optional: Enable account features (subscriptions, history) with:
        yt-cli --browser chrome
    EOS
  end

  test do
    assert_match "yt-cli", shell_output("#{bin}/yt-cli --help")
  end
end
