cask "satchel" do
  arch arm: "aarch64", intel: "x64"

  version "@VERSION@"
  sha256 arm:   "@ARM_SHA@",
         intel: "@X64_SHA@"

  url "https://github.com/MedAdemBHA/satchel/releases/download/v#{version}/Satchel_#{version}_#{arch}.dmg"
  name "Satchel"
  desc "Keyboard-first clipboard history with previews"
  homepage "https://github.com/MedAdemBHA/satchel"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on :macos

  app "Satchel.app"

  zap trash: [
    "~/Library/Application Support/io.github.MedAdemBHA.Satchel",
    "~/Library/Caches/io.github.MedAdemBHA.Satchel",
  ]

  caveats <<~EOS
    Satchel is not notarized yet. If macOS says it cannot be opened,
    right-click Satchel in Applications and choose Open, once.
  EOS
end
