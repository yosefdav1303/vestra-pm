Rest 773 290; [System.Windows.Forms.SendKeys]::SendWait("^{ADD}"); Hit "^Perbesar$|^Zoom in$" "Button"; Rest 773 300; 1..5 | % { [W]::keybd_event }; Shot "015-a"; Words "canvas"
