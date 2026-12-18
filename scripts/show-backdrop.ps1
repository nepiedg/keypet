param([string]$ImagePath)
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
[System.Windows.Forms.Application]::EnableVisualStyles()
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$form = New-Object System.Windows.Forms.Form
$form.FormBorderStyle = [System.Windows.Forms.FormBorderStyle]::None
$form.StartPosition = [System.Windows.Forms.FormStartPosition]::Manual
$form.Bounds = $screen
$form.ShowInTaskbar = $false
$form.TopMost = $true
$form.BackgroundImage = [System.Drawing.Image]::FromFile($ImagePath)
$form.BackgroundImageLayout = [System.Windows.Forms.ImageLayout]::Stretch
[System.Windows.Forms.Application]::Run($form)

