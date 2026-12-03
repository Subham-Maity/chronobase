cask "chronobase" do
  version "1.0.2"
  sha256 :no_check

  url "https://github.com/Subham-Maity/chronobase/releases/download/v#{version}/ChronoBase-macos-arm64.dmg"
  name "ChronoBase"
  desc "Local-first native database backup manager for PostgreSQL, MongoDB, MySQL, SQLite, and Redis"
  homepage "https://github.com/Subham-Maity/chronobase"

  app "ChronoBase.app"
  binary "#{appdir}/ChronoBase.app/Contents/MacOS/chronobase"
end
