#!/bin/sh
cd "$(dirname "$0")" || exit 1
./bin/skill-router --setup
result=$?
printf '\nPress Enter to close. '
read -r answer
exit "$result"
