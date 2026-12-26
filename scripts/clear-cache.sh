#!/bin/bash
set -e

CACHE_DIR="$HOME/Library/Caches/yt-cli"
DATA_DIR="$HOME/Library/Application Support/yt-cli"
CONFIG_DIR="$HOME/.config/yt-cli"

case "${1:-}" in
    thumbnails)
        rm -rf "$CACHE_DIR/thumbnails"
        echo "Cleared thumbnail cache"
        ;;
    data)
        rm -rf "$DATA_DIR"
        echo "Cleared saved data (videos, channels, history)"
        ;;
    config)
        rm -rf "$CONFIG_DIR"
        echo "Cleared config"
        ;;
    all)
        rm -rf "$CACHE_DIR" "$DATA_DIR"
        echo "Cleared all cache and data"
        ;;
    *)
        echo "Usage: $0 {thumbnails|data|config|all}"
        echo ""
        echo "  thumbnails  Clear cached thumbnail images ($CACHE_DIR/thumbnails/)"
        echo "  data        Clear saved videos, channels, search history ($DATA_DIR/)"
        echo "  config      Clear config file ($CONFIG_DIR/)"
        echo "  all         Clear everything except config"
        exit 1
        ;;
esac
