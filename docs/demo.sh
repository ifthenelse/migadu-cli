# Sourced (hidden) by docs/demo.tape. Needs DEMO_DOMAIN (your real domain; shown as example.org).
# DEMO_SECRET, if set, is a command that prints the mailbox JSON body for `<local_part> <name>`.
export DOMAIN=${DEMO_DOMAIN:?set DEMO_DOMAIN}
mask() { sed -e "s/${DOMAIN//./\\.}/example.org/g"; }
migadu() {
  local out; out=$(command migadu "$@" 2>&1)
  { jq -c '.mailboxes? // .address_aliases? // . | if type=="array" then .[] else . end
      | {address,name,destinations,state,can_send,can_receive,error} | with_entries(select(.value!=null and .value!=[]))' <<<"$out" 2>/dev/null || echo "$out"; } | mask
}
secret() {
  if [ -n "${DEMO_SECRET:-}" ]; then $DEMO_SECRET "$@"
  else printf '{"local_part":"%s","name":"%s","password":"%s"}\n' "$1" "$2" "$(openssl rand -base64 24)"; fi
}
