class YtCli < Formula
  desc "Terminal-based YouTube browser with thumbnails and a built-in terminal player"
  homepage "https://github.com/landonpoch/yt-cli"
  # Update this URL and sha256 when publishing a release
  url "https://github.com/landonpoch/yt-cli/archive/refs/tags/v0.1.0.tar.gz"
  sha256 "REPLACE_WITH_ACTUAL_SHA256"
  license "MIT"

  depends_on "pkgconf" => :build
  depends_on "rust" => :build
  # The built-in player decodes with FFmpeg and plays sound through mpv.
  depends_on "ffmpeg"
  depends_on "mpv"
  depends_on "yt-dlp"

  def install
    system "cargo", "install", *std_cargo_args
  end

  def caveats
    <<~EOS
      Videos play inside yt-cli. To open them in a separate window instead,
      press p to switch to mpv (installed) or vlc (brew install --cask vlc).

      Optional: Enable account features (subscriptions, history) with:
        yt-cli --browser chrome
    EOS
  end

  test do
    assert_match "yt-cli", shell_output("#{bin}/yt-cli --help")
  end
end
