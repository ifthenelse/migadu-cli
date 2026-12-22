# Live recording against a real domain: it creates mailboxes and aliases, so delete them before recording again.
# Record: DEMO_DOMAIN=<your domain> vhs docs/demo.tape   (DNS must already point at Migadu)
Output .github/assets/demo.gif
Require migadu
Require jq

Set Shell "bash"
Set FontSize 18
Set Width 1300
Set Height 620
Set Padding 20
Set Framerate 20
Set TypingSpeed 20ms
Set Theme "Catppuccin Mocha"
Set WaitTimeout 60s
Set WaitPattern /\$$/

Hide
Type "export PS1='$ '; source docs/demo.sh; clear"
Enter
Sleep 2s
Show

Type `echo "[Agent is running Cloudflare CLI to set up DNS entries]"`
Sleep 300ms
Enter
Wait
Sleep 1s
Type `migadu domains activate $DOMAIN`
Sleep 300ms
Enter
Wait
Sleep 2s
Type `clear`
Sleep 300ms
Enter
Wait
Sleep 200ms
Type `secret admin Postmaster | migadu mailboxes create -d $DOMAIN --json -`
Sleep 300ms
Enter
Wait
Sleep 1s
Type `secret hello "Hub Hello" | migadu mailboxes create -d $DOMAIN --json -`
Sleep 300ms
Enter
Wait
Sleep 1s
Type `secret noreply "Hub Noreply" | migadu mailboxes create -d $DOMAIN --json -`
Sleep 300ms
Enter
Wait
Sleep 1s
Type `secret dmarc "Hub DMARC" | migadu mailboxes create -d $DOMAIN --json -`
Sleep 300ms
Enter
Wait
Sleep 1s
Type `migadu aliases create -d $DOMAIN -f local_part=postmaster -f destinations=admin@$DOMAIN`
Sleep 300ms
Enter
Wait
Sleep 1s
Type `migadu aliases create -d $DOMAIN -f local_part=legal -f destinations=admin@$DOMAIN`
Sleep 300ms
Enter
Wait
Sleep 1s
Type `clear`
Sleep 300ms
Enter
Wait
Sleep 200ms
Type `migadu mailboxes list -d $DOMAIN`
Sleep 300ms
Enter
Wait
Sleep 1500ms
Type `migadu aliases list -d $DOMAIN`
Sleep 300ms
Enter
Wait
Sleep 4s
